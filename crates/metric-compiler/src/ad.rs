//! Symbolic automatic differentiation on [`ExprGraph`].
//!
//! Provides three complementary modes over the same hash-consed DAG:
//!
//! - [`diff_coord`] / [`diff_let`]: forward partial derivative `∂e/∂x^μ` or
//!   `∂e/∂u` (used for the full Christoffel tensor `Γ^μ_αβ`, Tier-2 second
//!   derivatives, and implicit residuals `∂F/∂u`).
//! - [`directional_diff`]: single-pass forward JVP `D_v e = v^μ ∂_μ e` (used
//!   for the contracted `k^ρ ∂_ρ (g_να k^α)` term of `geodesic_acceleration`).
//! - [`grad_coords`]: single-pass reverse VJP `∇_μ L = ∂L/∂x^μ` (used for
//!   the `½ ∂_ν (g_αβ k^α k^β)` term of `geodesic_acceleration`).
//!
//! All three modes handle [`LetKind::Implicit`] (task T13) via the Implicit
//! Function Theorem and [`LetKind::CustomDeriv`] via its stabilized partials.

use std::collections::{HashMap, HashSet};

use crate::expr::{BinOp, CompileError, Coord, Expr, ExprGraph, ExprId, LetId, LetKind, UnOp};

/// Differentiation target for [`diff_target`].
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum DiffTarget {
    Coord(Coord),
    Let(LetId),
}

/// Memoized symbolic differentiation session over an [`ExprGraph`].
#[derive(Default)]
pub struct DiffCache {
    /// Cached partial derivatives `(expr, target, hold_let) -> d_expr`.
    partials: HashMap<(ExprId, DiffTarget, Option<LetId>), ExprId>,
    /// Cached `inv_dF_du = -1 / (∂F/∂u)` for implicit let-bindings so all
    /// coordinate derivatives share a single division.
    implicit_neg_inv_df_du: HashMap<LetId, ExprId>,
    /// Cached `∂u/∂x^μ` for implicit let-bindings.
    implicit_coord_deriv: HashMap<(LetId, Coord), ExprId>,
}

impl DiffCache {
    pub fn new() -> Self {
        Self::default()
    }

    /// Partial derivative `∂expr/∂x^μ`.
    pub fn diff_coord(
        &mut self,
        graph: &mut ExprGraph,
        expr: ExprId,
        coord: Coord,
    ) -> Result<ExprId, CompileError> {
        self.diff(graph, expr, DiffTarget::Coord(coord), &[])
    }

    /// Partial derivative `∂expr/∂u` with respect to a let-bound variable `u`.
    pub fn diff_let(
        &mut self,
        graph: &mut ExprGraph,
        expr: ExprId,
        let_id: LetId,
    ) -> Result<ExprId, CompileError> {
        self.diff(graph, expr, DiffTarget::Let(let_id), &[])
    }

    /// Computes and caches `-1 / (∂F/∂u)` for an implicit binding `u`.
    fn neg_inv_df_du(&mut self, graph: &mut ExprGraph, id: LetId) -> Result<ExprId, CompileError> {
        if let Some(&cached) = self.implicit_neg_inv_df_du.get(&id) {
            return Ok(cached);
        }
        let (name, residual) = match graph.let_binding(id).kind {
            LetKind::Implicit { residual, .. } => (graph.let_binding(id).name.clone(), residual),
            _ => unreachable!("neg_inv_df_du called on non-implicit let"),
        };
        let df_du = self.diff(graph, residual, DiffTarget::Let(id), &[])?;
        if graph.is_zero(df_du) {
            return Err(CompileError::DegenerateImplicitResidual { name });
        }
        let neg_one = graph.constant(-1.0);
        let raw = graph.div(neg_one, df_du);
        let bound = graph.let_explicit(format!("neg_inv_dF_d{name}"), raw);
        self.implicit_neg_inv_df_du.insert(id, bound);
        Ok(bound)
    }

    fn diff(
        &mut self,
        graph: &mut ExprGraph,
        expr: ExprId,
        target: DiffTarget,
        hold: &[LetId],
    ) -> Result<ExprId, CompileError> {
        let hold_key = if hold.len() <= 1 {
            Some(hold.first().copied())
        } else {
            None
        };
        if let Some(hk) = hold_key
            && let Some(&cached) = self.partials.get(&(expr, target, hk))
        {
            return Ok(cached);
        }

        let node = graph.node(expr).clone();
        let res = match node {
            Expr::Const(_) | Expr::Momentum(_) | Expr::Param(_) => graph.zero(),
            Expr::Coord(c) => {
                if target == DiffTarget::Coord(c) {
                    graph.one()
                } else {
                    graph.zero()
                }
            }
            Expr::LetRef(id) => {
                if target == DiffTarget::Let(id) {
                    graph.one()
                } else if hold.contains(&id) {
                    graph.zero()
                } else {
                    match graph.let_binding(id).kind.clone() {
                        LetKind::Explicit { value } => self.diff(graph, value, target, hold)?,
                        LetKind::Implicit { residual, .. } => match target {
                            DiffTarget::Let(_) => graph.zero(),
                            DiffTarget::Coord(c) => {
                                if hold.is_empty()
                                    && let Some(&cached) = self.implicit_coord_deriv.get(&(id, c))
                                {
                                    return Ok(cached);
                                }
                                let mut next_hold = hold.to_vec();
                                next_hold.push(id);
                                let df_dc = self.diff(graph, residual, target, &next_hold)?;
                                if graph.is_zero(df_dc) {
                                    let z = graph.zero();
                                    if hold.is_empty() {
                                        self.implicit_coord_deriv.insert((id, c), z);
                                    }
                                    z
                                } else {
                                    let factor = self.neg_inv_df_du(graph, id)?;
                                    let raw = graph.mul(df_dc, factor);
                                    let name = graph.let_binding(id).name.clone();
                                    if hold.is_empty() {
                                        let bound = graph
                                            .let_explicit(format!("d{name}_d{}", c.name()), raw);
                                        self.implicit_coord_deriv.insert((id, c), bound);
                                        bound
                                    } else {
                                        raw
                                    }
                                }
                            }
                        },
                        LetKind::CustomDeriv { d_dx, .. } => match target {
                            DiffTarget::Coord(c) => d_dx[c.index()],
                            DiffTarget::Let(_) => graph.zero(),
                        },
                    }
                }
            }
            Expr::Unary(op, a) => {
                let da = self.diff(graph, a, target, hold)?;
                diff_unary(graph, op, expr, a, da)
            }
            Expr::Binary(op, a, b) => {
                let da = self.diff(graph, a, target, hold)?;
                let db = self.diff(graph, b, target, hold)?;
                diff_binary(graph, op, expr, a, b, da, db)
            }
            Expr::PowI(a, n) => {
                let da = self.diff(graph, a, target, hold)?;
                if graph.is_zero(da) {
                    graph.zero()
                } else {
                    let nc = graph.constant(f64::from(n));
                    let p = graph.powi(a, n - 1);
                    let t = graph.mul(nc, p);
                    graph.mul(t, da)
                }
            }
            Expr::Select {
                op,
                lhs,
                rhs,
                then_expr,
                else_expr,
            } => {
                let dt = self.diff(graph, then_expr, target, hold)?;
                let de = self.diff(graph, else_expr, target, hold)?;
                graph.select(op, lhs, rhs, dt, de)
            }
        };

        if let Some(hk) = hold_key {
            self.partials.insert((expr, target, hk), res);
        }
        Ok(res)
    }

    /// Single-pass forward directional derivative `D_dir e = Σ_μ dir[μ] ∂_μ e`
    /// for a batch of expressions, sharing all intermediate tangents.
    pub fn directional_diff(
        &mut self,
        graph: &mut ExprGraph,
        exprs: &[ExprId],
        dir: [ExprId; 4],
    ) -> Result<Vec<ExprId>, CompileError> {
        let mut memo = HashMap::new();
        let mut out = Vec::with_capacity(exprs.len());
        for &e in exprs {
            out.push(self.jvp(graph, e, dir, &[], &mut memo)?);
        }
        Ok(out)
    }

    fn jvp(
        &mut self,
        graph: &mut ExprGraph,
        expr: ExprId,
        dir: [ExprId; 4],
        hold: &[LetId],
        memo: &mut HashMap<(ExprId, Option<LetId>), ExprId>,
    ) -> Result<ExprId, CompileError> {
        let hold_key = if hold.len() <= 1 {
            Some(hold.first().copied())
        } else {
            None
        };
        if let Some(hk) = hold_key
            && let Some(&cached) = memo.get(&(expr, hk))
        {
            return Ok(cached);
        }

        let node = graph.node(expr).clone();
        let res = match node {
            Expr::Const(_) | Expr::Momentum(_) | Expr::Param(_) => graph.zero(),
            Expr::Coord(c) => dir[c.index()],
            Expr::LetRef(id) => {
                if hold.contains(&id) {
                    graph.zero()
                } else {
                    match graph.let_binding(id).kind.clone() {
                        LetKind::Explicit { value } => self.jvp(graph, value, dir, hold, memo)?,
                        LetKind::Implicit { residual, .. } => {
                            let mut next_hold = hold.to_vec();
                            next_hold.push(id);
                            let df_dir = self.jvp(graph, residual, dir, &next_hold, memo)?;
                            if graph.is_zero(df_dir) {
                                graph.zero()
                            } else {
                                let factor = self.neg_inv_df_du(graph, id)?;
                                graph.mul(df_dir, factor)
                            }
                        }
                        LetKind::CustomDeriv { d_dx, .. } => graph.dot4(dir, d_dx),
                    }
                }
            }
            Expr::Unary(op, a) => {
                let da = self.jvp(graph, a, dir, hold, memo)?;
                diff_unary(graph, op, expr, a, da)
            }
            Expr::Binary(op, a, b) => {
                let da = self.jvp(graph, a, dir, hold, memo)?;
                let db = self.jvp(graph, b, dir, hold, memo)?;
                diff_binary(graph, op, expr, a, b, da, db)
            }
            Expr::PowI(a, n) => {
                let da = self.jvp(graph, a, dir, hold, memo)?;
                if graph.is_zero(da) {
                    graph.zero()
                } else {
                    let nc = graph.constant(f64::from(n));
                    let p = graph.powi(a, n - 1);
                    let t = graph.mul(nc, p);
                    graph.mul(t, da)
                }
            }
            Expr::Select {
                op,
                lhs,
                rhs,
                then_expr,
                else_expr,
            } => {
                let dt = self.jvp(graph, then_expr, dir, hold, memo)?;
                let de = self.jvp(graph, else_expr, dir, hold, memo)?;
                graph.select(op, lhs, rhs, dt, de)
            }
        };

        if let Some(hk) = hold_key {
            memo.insert((expr, hk), res);
        }
        Ok(res)
    }

    /// Single-pass reverse-mode gradient `[∂_t root, ∂_x root, ∂_y root, ∂_z root]`.
    pub fn grad_coords(
        &mut self,
        graph: &mut ExprGraph,
        root: ExprId,
    ) -> Result<[ExprId; 4], CompileError> {
        let one = graph.one();
        self.grad_coords_seeded(graph, root, one, &[])
    }

    fn grad_coords_seeded(
        &mut self,
        graph: &mut ExprGraph,
        root: ExprId,
        seed: ExprId,
        hold: &[LetId],
    ) -> Result<[ExprId; 4], CompileError> {
        if graph.is_zero(seed) {
            let z = graph.zero();
            return Ok([z; 4]);
        }

        // Collect topological post-order of the differentiable subgraph.
        let mut visited = HashSet::new();
        let mut order = Vec::new();
        collect_diff_order(graph, root, hold, &mut visited, &mut order);

        let z = graph.zero();
        let mut adjoints: HashMap<ExprId, ExprId> = HashMap::with_capacity(order.len());
        adjoints.insert(root, seed);
        let mut coord_grads = [z; 4];

        for &node_id in order.iter().rev() {
            let Some(&adj) = adjoints.get(&node_id) else {
                continue;
            };
            if graph.is_zero(adj) {
                continue;
            }

            let node = graph.node(node_id).clone();
            match node {
                Expr::Const(_) | Expr::Momentum(_) | Expr::Param(_) => {}
                Expr::Coord(c) => {
                    coord_grads[c.index()] = graph.add(coord_grads[c.index()], adj);
                }
                Expr::LetRef(id) => {
                    if hold.contains(&id) {
                        continue;
                    }
                    match graph.let_binding(id).kind.clone() {
                        LetKind::Explicit { value } => {
                            add_adj(graph, &mut adjoints, value, adj);
                        }
                        LetKind::Implicit { residual, .. } => {
                            // Adjoint Implicit Function Theorem:
                            //   F(u, x) = 0 => δu = -(∂F/∂u)^(-1) δ_x F
                            //   so seed for residual is -adj / (∂F/∂u).
                            let factor = self.neg_inv_df_du(graph, id)?;
                            let res_seed = graph.mul(adj, factor);
                            let mut next_hold = hold.to_vec();
                            next_hold.push(id);
                            let sub =
                                self.grad_coords_seeded(graph, residual, res_seed, &next_hold)?;
                            for mu in 0..4 {
                                coord_grads[mu] = graph.add(coord_grads[mu], sub[mu]);
                            }
                        }
                        LetKind::CustomDeriv { d_dx, .. } => {
                            for mu in 0..4 {
                                let term = graph.mul(adj, d_dx[mu]);
                                coord_grads[mu] = graph.add(coord_grads[mu], term);
                            }
                        }
                    }
                }
                Expr::Unary(op, a) => {
                    let da = vjp_unary(graph, op, node_id, a, adj);
                    add_adj(graph, &mut adjoints, a, da);
                }
                Expr::Binary(op, a, b) => {
                    let (da, db) = vjp_binary(graph, op, node_id, a, b, adj);
                    add_adj(graph, &mut adjoints, a, da);
                    add_adj(graph, &mut adjoints, b, db);
                }
                Expr::PowI(a, n) => {
                    let nc = graph.constant(f64::from(n));
                    let p = graph.powi(a, n - 1);
                    let loc = graph.mul(nc, p);
                    let da = graph.mul(adj, loc);
                    add_adj(graph, &mut adjoints, a, da);
                }
                Expr::Select {
                    op,
                    lhs,
                    rhs,
                    then_expr,
                    else_expr,
                } => {
                    let zero = graph.zero();
                    let dt = graph.select(op, lhs, rhs, adj, zero);
                    let de = graph.select(op, lhs, rhs, zero, adj);
                    add_adj(graph, &mut adjoints, then_expr, dt);
                    add_adj(graph, &mut adjoints, else_expr, de);
                }
            }
        }

        Ok(coord_grads)
    }
}

/// Convenience wrapper for a single coordinate partial derivative `∂expr/∂x^μ`.
pub fn diff_coord(
    graph: &mut ExprGraph,
    expr: ExprId,
    coord: Coord,
) -> Result<ExprId, CompileError> {
    DiffCache::new().diff_coord(graph, expr, coord)
}

/// Convenience wrapper for reverse-mode gradient `[∂_t, ∂_x, ∂_y, ∂_z]`.
pub fn grad_coords(graph: &mut ExprGraph, root: ExprId) -> Result<[ExprId; 4], CompileError> {
    DiffCache::new().grad_coords(graph, root)
}

/// Convenience wrapper for forward-mode directional derivative `D_dir`.
pub fn directional_diff(
    graph: &mut ExprGraph,
    exprs: &[ExprId],
    dir: [ExprId; 4],
) -> Result<Vec<ExprId>, CompileError> {
    DiffCache::new().directional_diff(graph, exprs, dir)
}

fn add_adj(
    graph: &mut ExprGraph,
    adjoints: &mut HashMap<ExprId, ExprId>,
    target: ExprId,
    delta: ExprId,
) {
    if graph.is_zero(delta) {
        return;
    }
    let cur = adjoints
        .get(&target)
        .copied()
        .unwrap_or_else(|| graph.zero());
    let next = graph.add(cur, delta);
    adjoints.insert(target, next);
}

fn collect_diff_order(
    graph: &ExprGraph,
    id: ExprId,
    hold: &[LetId],
    visited: &mut HashSet<ExprId>,
    order: &mut Vec<ExprId>,
) {
    if !visited.insert(id) {
        return;
    }
    match *graph.node(id) {
        Expr::Const(_) | Expr::Coord(_) | Expr::Momentum(_) | Expr::Param(_) => {}
        Expr::LetRef(lid) => {
            if !hold.contains(&lid)
                && let LetKind::Explicit { value } = graph.let_binding(lid).kind
            {
                collect_diff_order(graph, value, hold, visited, order);
            }
        }
        Expr::Unary(_, a) | Expr::PowI(a, _) => {
            collect_diff_order(graph, a, hold, visited, order);
        }
        Expr::Binary(_, a, b) => {
            collect_diff_order(graph, a, hold, visited, order);
            collect_diff_order(graph, b, hold, visited, order);
        }
        Expr::Select {
            then_expr,
            else_expr,
            ..
        } => {
            collect_diff_order(graph, then_expr, hold, visited, order);
            collect_diff_order(graph, else_expr, hold, visited, order);
        }
    }
    order.push(id);
}

fn diff_unary(graph: &mut ExprGraph, op: UnOp, orig: ExprId, a: ExprId, da: ExprId) -> ExprId {
    if graph.is_zero(da) {
        return graph.zero();
    }
    match op {
        UnOp::Neg => graph.neg(da),
        UnOp::Sqrt => {
            let two = graph.constant(2.0);
            let denom = graph.mul(two, orig);
            graph.div(da, denom)
        }
        UnOp::Exp => graph.mul(orig, da),
        UnOp::Ln => graph.div(da, a),
        UnOp::Sin => {
            let c = graph.cos(a);
            graph.mul(c, da)
        }
        UnOp::Cos => {
            let s = graph.sin(a);
            let ns = graph.neg(s);
            graph.mul(ns, da)
        }
        UnOp::Tanh => {
            // sech^2(a) = 1 / cosh^2(a) avoids 1 - tanh^2 cancellation at large |a|.
            let ch = graph.cosh(a);
            let ch2 = graph.sqr(ch);
            graph.div(da, ch2)
        }
        UnOp::Sinh => {
            let ch = graph.cosh(a);
            graph.mul(ch, da)
        }
        UnOp::Cosh => {
            let sh = graph.sinh(a);
            graph.mul(sh, da)
        }
        UnOp::Abs => {
            let zero = graph.zero();
            let neg_da = graph.neg(da);
            graph.select(crate::expr::CmpOp::Lt, a, zero, neg_da, da)
        }
    }
}

fn diff_binary(
    graph: &mut ExprGraph,
    op: BinOp,
    orig: ExprId,
    a: ExprId,
    b: ExprId,
    da: ExprId,
    db: ExprId,
) -> ExprId {
    match op {
        BinOp::Add => graph.add(da, db),
        BinOp::Sub => graph.sub(da, db),
        BinOp::Mul => {
            let t1 = graph.mul(da, b);
            let t2 = graph.mul(a, db);
            graph.add(t1, t2)
        }
        BinOp::Div => {
            if graph.is_zero(db) {
                graph.div(da, b)
            } else if graph.is_one(a) && graph.is_zero(da) {
                // d(1 / b) = -(1 / b)^2 * db: reuses `orig`, zero extra divisions!
                let orig2 = graph.sqr(orig);
                let prod = graph.mul(orig2, db);
                graph.neg(prod)
            } else if graph.is_zero(da) {
                let prod = graph.mul(a, db);
                let num = graph.neg(prod);
                let den = graph.sqr(b);
                graph.div(num, den)
            } else {
                let t1 = graph.mul(da, b);
                let t2 = graph.mul(a, db);
                let num = graph.sub(t1, t2);
                let den = graph.sqr(b);
                graph.div(num, den)
            }
        }
        BinOp::Min => graph.select(crate::expr::CmpOp::Le, a, b, da, db),
        BinOp::Max => graph.select(crate::expr::CmpOp::Ge, a, b, da, db),
    }
}

fn vjp_unary(graph: &mut ExprGraph, op: UnOp, orig: ExprId, a: ExprId, adj: ExprId) -> ExprId {
    diff_unary(graph, op, orig, a, adj)
}

fn vjp_binary(
    graph: &mut ExprGraph,
    op: BinOp,
    orig: ExprId,
    a: ExprId,
    b: ExprId,
    adj: ExprId,
) -> (ExprId, ExprId) {
    match op {
        BinOp::Add => (adj, adj),
        BinOp::Sub => (adj, graph.neg(adj)),
        BinOp::Mul => (graph.mul(adj, b), graph.mul(adj, a)),
        BinOp::Div => {
            if graph.is_one(a) {
                // d(1 / b) = -(1 / b)^2 * db: zero extra divisions!
                let orig2 = graph.sqr(orig);
                let prod = graph.mul(orig2, adj);
                (graph.zero(), graph.neg(prod))
            } else {
                let da = graph.div(adj, b);
                let a_adj = graph.mul(a, adj);
                let neg_a_adj = graph.neg(a_adj);
                let b2 = graph.sqr(b);
                let db = graph.div(neg_a_adj, b2);
                (da, db)
            }
        }
        BinOp::Min => {
            let zero = graph.zero();
            let da = graph.select(crate::expr::CmpOp::Le, a, b, adj, zero);
            let db = graph.select(crate::expr::CmpOp::Le, a, b, zero, adj);
            (da, db)
        }
        BinOp::Max => {
            let zero = graph.zero();
            let da = graph.select(crate::expr::CmpOp::Ge, a, b, adj, zero);
            let db = graph.select(crate::expr::CmpOp::Ge, a, b, zero, adj);
            (da, db)
        }
    }
}
