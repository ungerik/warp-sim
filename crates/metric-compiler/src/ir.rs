//! Structured SSA IR lowered from [`ExprGraph`] with dead-code elimination,
//! common-subexpression sharing, branch-safe `Select` sinking, and a direct
//! `f64` interpreter.
//!
//! Lowering guarantees that subexpressions used exclusively in one branch of a
//! [`Expr::Select`] (such as `x / r` in an `r == 0` guard or `exp(...)` inside
//! a bubble cutoff) are sunk into that branch and never evaluated when the
//! branch is not taken — avoiding NaN/Inf under both IEEE-754 and Metal
//! fast-math.

use std::collections::{HashMap, HashSet};

use crate::expr::{
    BinOp, CmpOp, CompileError, CompileLimits, Coord, Expr, ExprGraph, ExprId, Momentum, ParamDecl,
    ParamId, UnOp,
};

/// SSA value slot index inside a [`Program`].
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Reg(pub u32);

/// Operand of an SSA instruction (either a previously computed register or an
/// inline leaf).
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Atom {
    Reg(Reg),
    Const(f64),
    Coord(Coord),
    Momentum(Momentum),
    Param(ParamId),
}

/// Right-hand side of an SSA assignment `let reg = rhs;`.
#[derive(Clone, Debug)]
pub enum Rhs {
    Atom(Atom),
    Unary(UnOp, Atom),
    Binary(BinOp, Atom, Atom),
    PowI(Atom, i32),
    /// Branchless select (both operands already evaluated in enclosing scope).
    Select {
        op: CmpOp,
        lhs: Atom,
        rhs: Atom,
        then_val: Atom,
        else_val: Atom,
    },
    /// Short-circuiting conditional block when at least one branch owns
    /// statements (e.g., guarded divisions or exponentials).
    If {
        op: CmpOp,
        lhs: Atom,
        rhs: Atom,
        then_block: Block,
        then_val: Atom,
        else_block: Block,
        else_val: Atom,
    },
}

/// One SSA binding: `let dst = rhs;`.
#[derive(Clone, Debug)]
pub struct Stmt {
    pub dst: Reg,
    /// Optional human-readable hint (from `LetBinding::name`).
    pub hint: Option<String>,
    pub rhs: Rhs,
}

/// A straight-line sequence of SSA statements.
#[derive(Clone, Debug, Default)]
pub struct Block {
    pub stmts: Vec<Stmt>,
}

/// A lowered SSA program ready for direct `f64` evaluation or Rust/WGSL codegen.
#[derive(Clone, Debug)]
pub struct Program {
    pub params: Vec<ParamDecl>,
    pub num_regs: usize,
    pub body: Block,
    pub outputs: Vec<Atom>,
}

/// Static operation statistics for a lowered [`Program`].
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ProgramStats {
    pub total_stmts: usize,
    pub add_sub: usize,
    pub mul: usize,
    pub div: usize,
    pub sqrt: usize,
    pub transcendental: usize,
    pub branches: usize,
    pub selects: usize,
}

impl Program {
    /// Lowers `outputs` from `graph` into a structured SSA [`Program`],
    /// enforcing `limits` up front.
    pub fn lower(
        graph: &ExprGraph,
        outputs: &[ExprId],
        limits: CompileLimits,
    ) -> Result<Self, CompileError> {
        graph.check_limits(outputs, limits)?;

        // 1. Collect reachable nodes in topological order (children before parents).
        let mut visited = HashSet::new();
        let mut topo = Vec::new();
        for &out in outputs {
            collect_eval_order(graph, out, &mut visited, &mut topo);
        }

        // 2. Count uses of each node across reachable nodes and outputs.
        let mut use_count: HashMap<ExprId, usize> = HashMap::with_capacity(topo.len());
        for &out in outputs {
            *use_count.entry(out).or_default() += 1;
        }
        for &id in &topo {
            for child in eval_children(graph, id) {
                *use_count.entry(child).or_default() += 1;
            }
        }

        // 3. Assign each node to the deepest Select branch region that dominates
        //    all of its uses (top-down in reverse topological order).
        let mut region_parent: Vec<Option<usize>> = vec![None]; // 0 = Root
        let mut select_regions: HashMap<ExprId, (usize, usize)> = HashMap::new();
        let mut owner: HashMap<ExprId, usize> = HashMap::with_capacity(topo.len());

        for &out in outputs {
            merge_owner(&mut owner, out, 0, &region_parent);
        }
        for &id in topo.iter().rev() {
            let Some(&reg) = owner.get(&id) else {
                continue;
            };
            match *graph.node(id) {
                Expr::Const(_) | Expr::Coord(_) | Expr::Momentum(_) | Expr::Param(_) => {}
                Expr::LetRef(lid) => {
                    let val = graph.let_binding(lid).value();
                    merge_owner(&mut owner, val, reg, &region_parent);
                }
                Expr::Unary(_, a) | Expr::PowI(a, _) => {
                    merge_owner(&mut owner, a, reg, &region_parent);
                }
                Expr::Binary(_, a, b) => {
                    merge_owner(&mut owner, a, reg, &region_parent);
                    merge_owner(&mut owner, b, reg, &region_parent);
                }
                Expr::Select {
                    lhs,
                    rhs,
                    then_expr,
                    else_expr,
                    ..
                } => {
                    merge_owner(&mut owner, lhs, reg, &region_parent);
                    merge_owner(&mut owner, rhs, reg, &region_parent);
                    let then_r = region_parent.len();
                    region_parent.push(Some(reg));
                    let else_r = region_parent.len();
                    region_parent.push(Some(reg));
                    select_regions.insert(id, (then_r, else_r));
                    merge_owner(&mut owner, then_expr, then_r, &region_parent);
                    merge_owner(&mut owner, else_expr, else_r, &region_parent);
                }
            }
        }

        // Group nodes by owner region, preserving topological order inside each region.
        let mut region_nodes: Vec<Vec<ExprId>> = vec![Vec::new(); region_parent.len()];
        for &id in &topo {
            if let Some(&r) = owner.get(&id) {
                region_nodes[r].push(id);
            }
        }

        let mut builder = Lowerer {
            graph,
            use_count: &use_count,
            select_regions: &select_regions,
            region_nodes: &region_nodes,
            atoms: HashMap::with_capacity(topo.len()),
            next_reg: 0,
        };

        let body = builder.emit_region(0);
        let out_atoms = outputs.iter().map(|&id| builder.atom_of(id)).collect();

        Ok(Program {
            params: graph.params().to_vec(),
            num_regs: builder.next_reg as usize,
            body,
            outputs: out_atoms,
        })
    }

    /// Evaluates the program in `f64` at coordinate `x`, momentum `k`, and
    /// parameter slice `params`.
    pub fn eval(&self, x: &[f64; 4], k: &[f64; 4], params: &[f64]) -> Vec<f64> {
        let mut regs = vec![0.0_f64; self.num_regs];
        eval_block(&self.body, x, k, params, &mut regs);
        self.outputs
            .iter()
            .map(|&a| eval_atom(a, x, k, params, &regs))
            .collect()
    }

    /// Counts static operations across all statements in this program.
    pub fn stats(&self) -> ProgramStats {
        let mut s = ProgramStats::default();
        count_block(&self.body, &mut s);
        s
    }
}

struct Lowerer<'a> {
    graph: &'a ExprGraph,
    use_count: &'a HashMap<ExprId, usize>,
    select_regions: &'a HashMap<ExprId, (usize, usize)>,
    region_nodes: &'a [Vec<ExprId>],
    atoms: HashMap<ExprId, Atom>,
    next_reg: u32,
}

impl<'a> Lowerer<'a> {
    fn alloc_reg(&mut self) -> Reg {
        let r = Reg(self.next_reg);
        self.next_reg += 1;
        r
    }

    fn atom_of(&self, id: ExprId) -> Atom {
        if let Some(&a) = self.atoms.get(&id) {
            return a;
        }
        match *self.graph.node(id) {
            Expr::Const(bits) => Atom::Const(f64::from_bits(bits)),
            Expr::Coord(c) => Atom::Coord(c),
            Expr::Momentum(m) => Atom::Momentum(m),
            Expr::Param(p) => Atom::Param(p),
            ref other => panic!("unlowered expr {id:?}: {other:?}"),
        }
    }

    fn emit_region(&mut self, region: usize) -> Block {
        let mut stmts = Vec::new();
        for &id in &self.region_nodes[region] {
            let node = self.graph.node(id).clone();
            match node {
                Expr::Const(bits) => {
                    self.atoms.insert(id, Atom::Const(f64::from_bits(bits)));
                }
                Expr::Coord(c) => {
                    self.atoms.insert(id, Atom::Coord(c));
                }
                Expr::Momentum(m) => {
                    self.atoms.insert(id, Atom::Momentum(m));
                }
                Expr::Param(p) => {
                    self.atoms.insert(id, Atom::Param(p));
                }
                Expr::LetRef(lid) => {
                    let binding = self.graph.let_binding(lid);
                    let val_atom = self.atom_of(binding.value());
                    // Give named let bindings a register if not already one, or alias.
                    match val_atom {
                        Atom::Reg(_) => {
                            self.atoms.insert(id, val_atom);
                        }
                        _ => {
                            let dst = self.alloc_reg();
                            stmts.push(Stmt {
                                dst,
                                hint: Some(binding.name.clone()),
                                rhs: Rhs::Atom(val_atom),
                            });
                            self.atoms.insert(id, Atom::Reg(dst));
                        }
                    }
                }
                Expr::Unary(op, a) => {
                    let dst = self.alloc_reg();
                    let aa = self.atom_of(a);
                    stmts.push(Stmt {
                        dst,
                        hint: None,
                        rhs: Rhs::Unary(op, aa),
                    });
                    self.atoms.insert(id, Atom::Reg(dst));
                }
                Expr::Binary(op, a, b) => {
                    let dst = self.alloc_reg();
                    let aa = self.atom_of(a);
                    let bb = self.atom_of(b);
                    stmts.push(Stmt {
                        dst,
                        hint: None,
                        rhs: Rhs::Binary(op, aa, bb),
                    });
                    self.atoms.insert(id, Atom::Reg(dst));
                }
                Expr::PowI(a, n) => {
                    let dst = self.alloc_reg();
                    let aa = self.atom_of(a);
                    stmts.push(Stmt {
                        dst,
                        hint: None,
                        rhs: Rhs::PowI(aa, n),
                    });
                    self.atoms.insert(id, Atom::Reg(dst));
                }
                Expr::Select {
                    op,
                    lhs,
                    rhs,
                    then_expr,
                    else_expr,
                } => {
                    let lhs_a = self.atom_of(lhs);
                    let rhs_a = self.atom_of(rhs);
                    let (then_r, else_r) = self.select_regions[&id];
                    let then_block = self.emit_region(then_r);
                    let then_val = self.atom_of(then_expr);
                    let else_block = self.emit_region(else_r);
                    let else_val = self.atom_of(else_expr);
                    let dst = self.alloc_reg();
                    let stmt_rhs = if then_block.stmts.is_empty() && else_block.stmts.is_empty() {
                        Rhs::Select {
                            op,
                            lhs: lhs_a,
                            rhs: rhs_a,
                            then_val,
                            else_val,
                        }
                    } else {
                        Rhs::If {
                            op,
                            lhs: lhs_a,
                            rhs: rhs_a,
                            then_block,
                            then_val,
                            else_block,
                            else_val,
                        }
                    };
                    stmts.push(Stmt {
                        dst,
                        hint: None,
                        rhs: stmt_rhs,
                    });
                    self.atoms.insert(id, Atom::Reg(dst));
                }
            }
            // Touch use_count to keep compiler happy & ready for future single-use inlining.
            let _ = self.use_count.get(&id);
        }
        Block { stmts }
    }
}

fn eval_children(graph: &ExprGraph, id: ExprId) -> Vec<ExprId> {
    match *graph.node(id) {
        Expr::Const(_) | Expr::Coord(_) | Expr::Momentum(_) | Expr::Param(_) => Vec::new(),
        Expr::LetRef(lid) => vec![graph.let_binding(lid).value()],
        Expr::Unary(_, a) | Expr::PowI(a, _) => vec![a],
        Expr::Binary(_, a, b) => vec![a, b],
        Expr::Select {
            lhs,
            rhs,
            then_expr,
            else_expr,
            ..
        } => vec![lhs, rhs, then_expr, else_expr],
    }
}

fn collect_eval_order(
    graph: &ExprGraph,
    id: ExprId,
    visited: &mut HashSet<ExprId>,
    order: &mut Vec<ExprId>,
) {
    if !visited.insert(id) {
        return;
    }
    for child in eval_children(graph, id) {
        collect_eval_order(graph, child, visited, order);
    }
    order.push(id);
}

fn region_depth(mut r: usize, parent: &[Option<usize>]) -> usize {
    let mut d = 0;
    while let Some(p) = parent[r] {
        r = p;
        d += 1;
    }
    d
}

fn lca(mut a: usize, mut b: usize, parent: &[Option<usize>]) -> usize {
    let mut da = region_depth(a, parent);
    let mut db = region_depth(b, parent);
    while da > db {
        a = parent[a].unwrap();
        da -= 1;
    }
    while db > da {
        b = parent[b].unwrap();
        db -= 1;
    }
    while a != b {
        a = parent[a].unwrap();
        b = parent[b].unwrap();
    }
    a
}

fn merge_owner(
    owner: &mut HashMap<ExprId, usize>,
    id: ExprId,
    region: usize,
    parent: &[Option<usize>],
) {
    match owner.get(&id).copied() {
        None => {
            owner.insert(id, region);
        }
        Some(prev) => {
            let joined = lca(prev, region, parent);
            owner.insert(id, joined);
        }
    }
}

fn eval_atom(a: Atom, x: &[f64; 4], k: &[f64; 4], params: &[f64], regs: &[f64]) -> f64 {
    match a {
        Atom::Reg(r) => regs[r.0 as usize],
        Atom::Const(c) => c,
        Atom::Coord(c) => x[c.index()],
        Atom::Momentum(m) => k[m.index()],
        Atom::Param(p) => params[p.0 as usize],
    }
}

fn eval_block(block: &Block, x: &[f64; 4], k: &[f64; 4], params: &[f64], regs: &mut [f64]) {
    for stmt in &block.stmts {
        let val = match &stmt.rhs {
            Rhs::Atom(a) => eval_atom(*a, x, k, params, regs),
            Rhs::Unary(op, a) => {
                let v = eval_atom(*a, x, k, params, regs);
                match op {
                    UnOp::Neg => -v,
                    UnOp::Sqrt => v.sqrt(),
                    UnOp::Exp => v.exp(),
                    UnOp::Ln => v.ln(),
                    UnOp::Sin => v.sin(),
                    UnOp::Cos => v.cos(),
                    UnOp::Tanh => v.tanh(),
                    UnOp::Sinh => v.sinh(),
                    UnOp::Cosh => v.cosh(),
                    UnOp::Abs => v.abs(),
                }
            }
            Rhs::Binary(op, a, b) => {
                let va = eval_atom(*a, x, k, params, regs);
                let vb = eval_atom(*b, x, k, params, regs);
                match op {
                    BinOp::Add => va + vb,
                    BinOp::Sub => va - vb,
                    BinOp::Mul => va * vb,
                    BinOp::Div => va / vb,
                    BinOp::Min => va.min(vb),
                    BinOp::Max => va.max(vb),
                }
            }
            Rhs::PowI(a, n) => eval_atom(*a, x, k, params, regs).powi(*n),
            Rhs::Select {
                op,
                lhs,
                rhs,
                then_val,
                else_val,
            } => {
                let l = eval_atom(*lhs, x, k, params, regs);
                let r = eval_atom(*rhs, x, k, params, regs);
                if op.eval(l, r) {
                    eval_atom(*then_val, x, k, params, regs)
                } else {
                    eval_atom(*else_val, x, k, params, regs)
                }
            }
            Rhs::If {
                op,
                lhs,
                rhs,
                then_block,
                then_val,
                else_block,
                else_val,
            } => {
                let l = eval_atom(*lhs, x, k, params, regs);
                let r = eval_atom(*rhs, x, k, params, regs);
                if op.eval(l, r) {
                    eval_block(then_block, x, k, params, regs);
                    eval_atom(*then_val, x, k, params, regs)
                } else {
                    eval_block(else_block, x, k, params, regs);
                    eval_atom(*else_val, x, k, params, regs)
                }
            }
        };
        regs[stmt.dst.0 as usize] = val;
    }
}

fn count_block(block: &Block, s: &mut ProgramStats) {
    for stmt in &block.stmts {
        s.total_stmts += 1;
        match &stmt.rhs {
            Rhs::Atom(_) => {}
            Rhs::Unary(op, _) => match op {
                UnOp::Neg | UnOp::Abs => {}
                UnOp::Sqrt => s.sqrt += 1,
                UnOp::Exp
                | UnOp::Ln
                | UnOp::Sin
                | UnOp::Cos
                | UnOp::Tanh
                | UnOp::Sinh
                | UnOp::Cosh => {
                    s.transcendental += 1;
                }
            },
            Rhs::Binary(op, _, _) => match op {
                BinOp::Add | BinOp::Sub => s.add_sub += 1,
                BinOp::Mul => s.mul += 1,
                BinOp::Div => s.div += 1,
                BinOp::Min | BinOp::Max => s.selects += 1,
            },
            Rhs::PowI(_, n) => {
                let k = n.unsigned_abs() as usize;
                s.mul += k.saturating_sub(1).max(1);
                if *n < 0 {
                    s.div += 1;
                }
            }
            Rhs::Select { .. } => s.selects += 1,
            Rhs::If {
                then_block,
                else_block,
                ..
            } => {
                s.branches += 1;
                count_block(then_block, s);
                count_block(else_block, s);
            }
        }
    }
}
