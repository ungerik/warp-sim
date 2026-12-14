//! Symbolic expression DAG with hash-consing (structural CSE), algebraic
//! simplification, input caps, and explicit / implicit let-bound subexpressions
//! (task T13).
//!
//! Every node in [`ExprGraph`] is immutable once interned and identified by an
//! [`ExprId`]. Identical subexpressions share the same `ExprId` automatically,
//! keeping differentiated tensors compact without exponential tree blowup.
//!
//! Task T13: quantities defined implicitly by `F(u, x, params) = 0` — such as
//! the Kerr-Schild radius solving `r^4 - (x^2 + y^2 + z^2 - a^2) r^2 - a^2 z^2 = 0`
//! — are represented with [`LetKind::Implicit`]. Runtime code evaluates `u`
//! once via its closed-form or iterative `value`, while automatic
//! differentiation obtains `∂_μ u` via the Implicit Function Theorem
//! `-(∂F/∂x^μ) / (∂F/∂u)` instead of differentiating nested radicals.

use std::collections::HashMap;
use std::fmt;

use thiserror::Error;

/// Index of an interned node in [`ExprGraph`].
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct ExprId(pub u32);

/// Index of a declared scalar parameter in [`ExprGraph`].
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct ParamId(pub u32);

/// Index of a let-bound subexpression in [`ExprGraph`].
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct LetId(pub u32);

/// Spacetime coordinate index `x^μ = (t, x, y, z)`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
#[repr(u8)]
pub enum Coord {
    T = 0,
    X = 1,
    Y = 2,
    Z = 3,
}

impl Coord {
    pub const ALL: [Self; 4] = [Self::T, Self::X, Self::Y, Self::Z];

    pub fn index(self) -> usize {
        self as usize
    }

    pub fn name(self) -> &'static str {
        match self {
            Self::T => "t",
            Self::X => "x",
            Self::Y => "y",
            Self::Z => "z",
        }
    }
}

/// Ray 4-momentum component `k^μ = (k^t, k^x, k^y, k^z)`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
#[repr(u8)]
pub enum Momentum {
    Kt = 0,
    Kx = 1,
    Ky = 2,
    Kz = 3,
}

impl Momentum {
    pub const ALL: [Self; 4] = [Self::Kt, Self::Kx, Self::Ky, Self::Kz];

    pub fn index(self) -> usize {
        self as usize
    }

    pub fn name(self) -> &'static str {
        match self {
            Self::Kt => "kt",
            Self::Kx => "kx",
            Self::Ky => "ky",
            Self::Kz => "kz",
        }
    }
}

/// Unary scalar operations.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum UnOp {
    Neg,
    Sqrt,
    Exp,
    Ln,
    Sin,
    Cos,
    Tanh,
    Sinh,
    Cosh,
    Abs,
}

/// Binary scalar operations.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum BinOp {
    Add,
    Sub,
    Mul,
    Div,
    Min,
    Max,
}

/// Comparison operators for piecewise [`Expr::Select`] nodes.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum CmpOp {
    Lt,
    Le,
    Gt,
    Ge,
    Eq,
    Ne,
}

impl CmpOp {
    pub fn eval(self, a: f64, b: f64) -> bool {
        match self {
            Self::Lt => a < b,
            Self::Le => a <= b,
            Self::Gt => a > b,
            Self::Ge => a >= b,
            Self::Eq => a == b,
            Self::Ne => a != b,
        }
    }

    pub fn symbol(self) -> &'static str {
        match self {
            Self::Lt => "<",
            Self::Le => "<=",
            Self::Gt => ">",
            Self::Ge => ">=",
            Self::Eq => "==",
            Self::Ne => "!=",
        }
    }
}

/// One node in the expression DAG.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum Expr {
    /// Finite `f64` constant stored as normalized IEEE-754 bits (`-0.0` -> `+0.0`).
    Const(u64),
    /// Spacetime coordinate `x^μ`.
    Coord(Coord),
    /// Ray 4-momentum component `k^μ`.
    Momentum(Momentum),
    /// Named scalar parameter.
    Param(ParamId),
    /// Reference to a let-bound subexpression (explicit, implicit, or custom-derivative).
    LetRef(LetId),
    /// Unary operation.
    Unary(UnOp, ExprId),
    /// Binary operation.
    Binary(BinOp, ExprId, ExprId),
    /// Integer power `base^exp` (`exp != 0, 1`).
    PowI(ExprId, i32),
    /// Piecewise selection: `if lhs <op> rhs { then_expr } else { else_expr }`.
    Select {
        op: CmpOp,
        lhs: ExprId,
        rhs: ExprId,
        then_expr: ExprId,
        else_expr: ExprId,
    },
}

/// Declaration of a scalar parameter with optional backend-specific bindings.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ParamDecl {
    /// Canonical parameter name (used in Rust/WGSL if no override is set).
    pub name: String,
    /// Expression emitted in Rust (e.g. `"mass"` or `"e.p0[0]"`).
    pub rust_expr: Option<String>,
    /// Expression emitted in WGSL (e.g. `"scene.entities[0].p0.x"` or `"e.p0.x"`).
    pub wgsl_expr: Option<String>,
}

/// How a let-bound subexpression is evaluated and differentiated.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum LetKind {
    /// Explicit binding: `let name = value;`. Differentiated via chain rule.
    Explicit { value: ExprId },
    /// Implicitly defined quantity (task T13): evaluated at runtime by `value`,
    /// satisfying `residual(name, x, params) = 0`. Differentiated via the
    /// Implicit Function Theorem: `∂_μ name = -(∂residual/∂x^μ) / (∂residual/∂name)`.
    Implicit { value: ExprId, residual: ExprId },
    /// Explicit binding with custom stabilized partial derivatives `∂name/∂x^μ`
    /// (for removable singularities such as `sinh(u)/u` at `r = 0`).
    CustomDeriv { value: ExprId, d_dx: [ExprId; 4] },
}

/// A named let-bound subexpression stored in [`ExprGraph`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LetBinding {
    pub name: String,
    pub kind: LetKind,
}

impl LetBinding {
    /// The runtime evaluation expression for this binding.
    pub fn value(&self) -> ExprId {
        match self.kind {
            LetKind::Explicit { value }
            | LetKind::Implicit { value, .. }
            | LetKind::CustomDeriv { value, .. } => value,
        }
    }
}

/// Input caps enforced before lowering or emitting code (TODO D19.4).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CompileLimits {
    /// Maximum total interned nodes allowed in an [`ExprGraph`].
    pub max_nodes: usize,
    /// Maximum DAG depth allowed for any output expression.
    pub max_depth: usize,
}

impl Default for CompileLimits {
    fn default() -> Self {
        Self {
            max_nodes: 100_000,
            max_depth: 512,
        }
    }
}

/// Errors produced during expression validation, differentiation, or emission.
#[derive(Clone, Debug, Error, PartialEq, Eq)]
pub enum CompileError {
    #[error("expression graph has {nodes} nodes, exceeding the limit of {limit}")]
    NodeLimitExceeded { nodes: usize, limit: usize },
    #[error("expression depth {depth} exceeds the limit of {limit}")]
    DepthLimitExceeded { depth: usize, limit: usize },
    #[error(
        "implicit binding `{name}` has zero partial derivative ∂F/∂{name}; residual does not depend on `{name}`"
    )]
    DegenerateImplicitResidual { name: String },
    #[error("invalid constant: {message}")]
    InvalidConstant { message: String },
    #[error("metric specification error: {message}")]
    InvalidMetric { message: String },
}

fn canonical_bits(v: f64) -> u64 {
    assert!(
        v.is_finite(),
        "expression constants must be finite, got {v}"
    );
    if v == 0.0 {
        0.0_f64.to_bits()
    } else {
        v.to_bits()
    }
}

/// Hash-consed symbolic expression DAG.
#[derive(Clone, Debug, Default)]
pub struct ExprGraph {
    nodes: Vec<Expr>,
    intern: HashMap<Expr, ExprId>,
    params: Vec<ParamDecl>,
    param_by_name: HashMap<String, ParamId>,
    lets: Vec<LetBinding>,
}

impl ExprGraph {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn node_count(&self) -> usize {
        self.nodes.len()
    }

    pub fn node(&self, id: ExprId) -> &Expr {
        &self.nodes[id.0 as usize]
    }

    pub fn params(&self) -> &[ParamDecl] {
        &self.params
    }

    pub fn param_decl(&self, id: ParamId) -> &ParamDecl {
        &self.params[id.0 as usize]
    }

    pub fn lets(&self) -> &[LetBinding] {
        &self.lets
    }

    pub fn let_binding(&self, id: LetId) -> &LetBinding {
        &self.lets[id.0 as usize]
    }

    fn intern(&mut self, expr: Expr) -> ExprId {
        if let Some(&id) = self.intern.get(&expr) {
            return id;
        }
        let id = ExprId(u32::try_from(self.nodes.len()).expect("ExprGraph node limit overflow"));
        self.nodes.push(expr.clone());
        self.intern.insert(expr, id);
        id
    }

    /// Returns `Some(val)` if `id` is a constant node.
    pub fn as_const(&self, id: ExprId) -> Option<f64> {
        match *self.node(id) {
            Expr::Const(bits) => Some(f64::from_bits(bits)),
            _ => None,
        }
    }

    pub fn is_zero(&self, id: ExprId) -> bool {
        self.as_const(id) == Some(0.0)
    }

    pub fn is_one(&self, id: ExprId) -> bool {
        self.as_const(id) == Some(1.0)
    }

    /// Declares or retrieves a named scalar parameter.
    pub fn param(&mut self, name: impl Into<String>) -> ExprId {
        let name = name.into();
        let pid = if let Some(&existing) = self.param_by_name.get(&name) {
            existing
        } else {
            let pid = ParamId(u32::try_from(self.params.len()).expect("too many params"));
            self.params.push(ParamDecl {
                name: name.clone(),
                rust_expr: None,
                wgsl_expr: None,
            });
            self.param_by_name.insert(name, pid);
            pid
        };
        self.intern(Expr::Param(pid))
    }

    /// Declares a parameter with explicit Rust and WGSL access expressions.
    pub fn param_bound(
        &mut self,
        name: impl Into<String>,
        rust_expr: impl Into<String>,
        wgsl_expr: impl Into<String>,
    ) -> ExprId {
        let name = name.into();
        let pid = if let Some(&existing) = self.param_by_name.get(&name) {
            self.params[existing.0 as usize].rust_expr = Some(rust_expr.into());
            self.params[existing.0 as usize].wgsl_expr = Some(wgsl_expr.into());
            existing
        } else {
            let pid = ParamId(u32::try_from(self.params.len()).expect("too many params"));
            self.params.push(ParamDecl {
                name: name.clone(),
                rust_expr: Some(rust_expr.into()),
                wgsl_expr: Some(wgsl_expr.into()),
            });
            self.param_by_name.insert(name, pid);
            pid
        };
        self.intern(Expr::Param(pid))
    }

    /// Returns the [`ParamId`] for a parameter name, if declared.
    pub fn param_id(&self, name: &str) -> Option<ParamId> {
        self.param_by_name.get(name).copied()
    }

    /// Finite constant `f64`.
    pub fn constant(&mut self, v: f64) -> ExprId {
        self.intern(Expr::Const(canonical_bits(v)))
    }

    pub fn zero(&mut self) -> ExprId {
        self.constant(0.0)
    }

    pub fn one(&mut self) -> ExprId {
        self.constant(1.0)
    }

    /// Spacetime coordinate `x^μ`.
    pub fn coord(&mut self, c: Coord) -> ExprId {
        self.intern(Expr::Coord(c))
    }

    /// All four spacetime coordinates `[t, x, y, z]`.
    pub fn coords(&mut self) -> [ExprId; 4] {
        [
            self.coord(Coord::T),
            self.coord(Coord::X),
            self.coord(Coord::Y),
            self.coord(Coord::Z),
        ]
    }

    /// Ray 4-momentum component `k^μ`.
    pub fn momentum(&mut self, m: Momentum) -> ExprId {
        self.intern(Expr::Momentum(m))
    }

    /// All four momentum components `[kt, kx, ky, kz]`.
    pub fn momenta(&mut self) -> [ExprId; 4] {
        [
            self.momentum(Momentum::Kt),
            self.momentum(Momentum::Kx),
            self.momentum(Momentum::Ky),
            self.momentum(Momentum::Kz),
        ]
    }

    /// Explicit let-bound subexpression: `let name = value;`.
    pub fn let_explicit(&mut self, name: impl Into<String>, value: ExprId) -> ExprId {
        let id = LetId(u32::try_from(self.lets.len()).expect("too many let bindings"));
        self.lets.push(LetBinding {
            name: name.into(),
            kind: LetKind::Explicit { value },
        });
        self.intern(Expr::LetRef(id))
    }

    /// Implicit let-bound subexpression (task T13):
    /// `name` is evaluated at runtime by `value` and satisfies
    /// `build_residual(g, var) = 0`.
    ///
    /// Automatic differentiation computes `∂_μ var = -(∂F/∂x^μ) / (∂F/∂var)`
    /// via the Implicit Function Theorem rather than differentiating `value`.
    pub fn let_implicit<F>(
        &mut self,
        name: impl Into<String>,
        value: ExprId,
        build_residual: F,
    ) -> ExprId
    where
        F: FnOnce(&mut Self, ExprId) -> ExprId,
    {
        let id = LetId(u32::try_from(self.lets.len()).expect("too many let bindings"));
        // Placeholder so `LetRef(id)` is valid while constructing `residual`.
        self.lets.push(LetBinding {
            name: name.into(),
            kind: LetKind::Explicit { value },
        });
        let var = self.intern(Expr::LetRef(id));
        let residual = build_residual(self, var);
        self.lets[id.0 as usize].kind = LetKind::Implicit { value, residual };
        var
    }

    /// Let-bound subexpression with explicit stabilized partial derivatives
    /// `d_dx[mu] = ∂var/∂x^μ` (useful for removable 0/0 singularities).
    pub fn let_custom_deriv<F>(
        &mut self,
        name: impl Into<String>,
        value: ExprId,
        build_derivs: F,
    ) -> ExprId
    where
        F: FnOnce(&mut Self, ExprId) -> [ExprId; 4],
    {
        let id = LetId(u32::try_from(self.lets.len()).expect("too many let bindings"));
        self.lets.push(LetBinding {
            name: name.into(),
            kind: LetKind::Explicit { value },
        });
        let var = self.intern(Expr::LetRef(id));
        let d_dx = build_derivs(self, var);
        self.lets[id.0 as usize].kind = LetKind::CustomDeriv { value, d_dx };
        var
    }

    /// Strips a leading negation if present.
    fn unwrap_neg(&self, id: ExprId) -> Option<ExprId> {
        match *self.node(id) {
            Expr::Unary(UnOp::Neg, inner) => Some(inner),
            _ => None,
        }
    }

    /// Extracts `(coeff, base)` if `id` is `c * base`, `-base`, or `base`.
    fn split_const_mul(&self, id: ExprId) -> (f64, ExprId) {
        match *self.node(id) {
            Expr::Unary(UnOp::Neg, inner) => (-1.0, inner),
            Expr::Binary(BinOp::Mul, a, b) => {
                if let Some(c) = self.as_const(a) {
                    (c, b)
                } else if let Some(c) = self.as_const(b) {
                    (c, a)
                } else {
                    (1.0, id)
                }
            }
            _ => (1.0, id),
        }
    }

    pub fn neg(&mut self, a: ExprId) -> ExprId {
        if let Some(c) = self.as_const(a) {
            return self.constant(-c);
        }
        if let Some(inner) = self.unwrap_neg(a) {
            return inner;
        }
        if let Expr::Binary(BinOp::Mul, x, y) = *self.node(a) {
            if let Some(c) = self.as_const(x) {
                let nc = self.constant(-c);
                return self.mul(nc, y);
            }
            if let Some(c) = self.as_const(y) {
                let nc = self.constant(-c);
                return self.mul(x, nc);
            }
        }
        if let Expr::Binary(BinOp::Sub, x, y) = *self.node(a) {
            return self.sub(y, x);
        }
        self.intern(Expr::Unary(UnOp::Neg, a))
    }

    pub fn unary(&mut self, op: UnOp, a: ExprId) -> ExprId {
        if op == UnOp::Neg {
            return self.neg(a);
        }
        if let Some(c) = self.as_const(a) {
            let v = match op {
                UnOp::Neg => -c,
                UnOp::Sqrt => c.sqrt(),
                UnOp::Exp => c.exp(),
                UnOp::Ln => c.ln(),
                UnOp::Sin => c.sin(),
                UnOp::Cos => c.cos(),
                UnOp::Tanh => c.tanh(),
                UnOp::Sinh => c.sinh(),
                UnOp::Cosh => c.cosh(),
                UnOp::Abs => c.abs(),
            };
            if v.is_finite() {
                return self.constant(v);
            }
        }
        self.intern(Expr::Unary(op, a))
    }

    pub fn sqrt(&mut self, a: ExprId) -> ExprId {
        self.unary(UnOp::Sqrt, a)
    }
    pub fn exp(&mut self, a: ExprId) -> ExprId {
        self.unary(UnOp::Exp, a)
    }
    pub fn ln(&mut self, a: ExprId) -> ExprId {
        self.unary(UnOp::Ln, a)
    }
    pub fn sin(&mut self, a: ExprId) -> ExprId {
        self.unary(UnOp::Sin, a)
    }
    pub fn cos(&mut self, a: ExprId) -> ExprId {
        self.unary(UnOp::Cos, a)
    }
    pub fn tanh(&mut self, a: ExprId) -> ExprId {
        self.unary(UnOp::Tanh, a)
    }
    pub fn sinh(&mut self, a: ExprId) -> ExprId {
        self.unary(UnOp::Sinh, a)
    }
    pub fn cosh(&mut self, a: ExprId) -> ExprId {
        self.unary(UnOp::Cosh, a)
    }
    pub fn abs(&mut self, a: ExprId) -> ExprId {
        self.unary(UnOp::Abs, a)
    }

    pub fn add(&mut self, a: ExprId, b: ExprId) -> ExprId {
        if let (Some(ca), Some(cb)) = (self.as_const(a), self.as_const(b)) {
            let s = ca + cb;
            if s.is_finite() {
                return self.constant(s);
            }
        }
        if self.is_zero(a) {
            return b;
        }
        if self.is_zero(b) {
            return a;
        }
        if let Some(nb) = self.unwrap_neg(b) {
            return self.sub(a, nb);
        }
        if let Some(na) = self.unwrap_neg(a) {
            return self.sub(b, na);
        }
        // Combine like terms: c1 * x + c2 * x = (c1 + c2) * x
        let (ca, xa) = self.split_const_mul(a);
        let (cb, xb) = self.split_const_mul(b);
        if xa == xb && (ca + cb).is_finite() {
            let sum = self.constant(ca + cb);
            return self.mul(sum, xa);
        }
        // Canonical order for commutative hash-consing.
        let (lhs, rhs) = if a <= b { (a, b) } else { (b, a) };
        self.intern(Expr::Binary(BinOp::Add, lhs, rhs))
    }

    pub fn sub(&mut self, a: ExprId, b: ExprId) -> ExprId {
        if let (Some(ca), Some(cb)) = (self.as_const(a), self.as_const(b)) {
            let d = ca - cb;
            if d.is_finite() {
                return self.constant(d);
            }
        }
        if self.is_zero(b) {
            return a;
        }
        if self.is_zero(a) {
            return self.neg(b);
        }
        if a == b {
            return self.zero();
        }
        if let Some(nb) = self.unwrap_neg(b) {
            return self.add(a, nb);
        }
        // Combine like terms: c1 * x - c2 * x = (c1 - c2) * x
        let (ca, xa) = self.split_const_mul(a);
        let (cb, xb) = self.split_const_mul(b);
        if xa == xb && (ca - cb).is_finite() {
            let diff = self.constant(ca - cb);
            return self.mul(diff, xa);
        }
        self.intern(Expr::Binary(BinOp::Sub, a, b))
    }

    pub fn mul(&mut self, a: ExprId, b: ExprId) -> ExprId {
        if let (Some(ca), Some(cb)) = (self.as_const(a), self.as_const(b)) {
            let p = ca * cb;
            if p.is_finite() {
                return self.constant(p);
            }
        }
        if self.is_zero(a) || self.is_zero(b) {
            return self.zero();
        }
        if self.is_one(a) {
            return b;
        }
        if self.is_one(b) {
            return a;
        }
        if self.as_const(a) == Some(-1.0) {
            return self.neg(b);
        }
        if self.as_const(b) == Some(-1.0) {
            return self.neg(a);
        }
        // Pull negations out: (-a) * (-b) = a * b, (-a) * b = -(a * b).
        match (self.unwrap_neg(a), self.unwrap_neg(b)) {
            (Some(na), Some(nb)) => return self.mul(na, nb),
            (Some(na), None) => {
                let prod = self.mul(na, b);
                return self.neg(prod);
            }
            (None, Some(nb)) => {
                let prod = self.mul(a, nb);
                return self.neg(prod);
            }
            (None, None) => {}
        }
        // Fold nested constant factors: c1 * (c2 * x) = (c1 * c2) * x.
        if let Some(c1) = self.as_const(a) {
            let (c2, x) = self.split_const_mul(b);
            if x != b && (c1 * c2).is_finite() {
                let c = self.constant(c1 * c2);
                return self.mul(c, x);
            }
        }
        if let Some(c2) = self.as_const(b) {
            let (c1, x) = self.split_const_mul(a);
            if x != a && (c1 * c2).is_finite() {
                let c = self.constant(c1 * c2);
                return self.mul(c, x);
            }
        }
        // Canonical order: constants first, then by ExprId.
        let (lhs, rhs) = match (self.as_const(a).is_some(), self.as_const(b).is_some()) {
            (true, false) => (a, b),
            (false, true) => (b, a),
            _ if a <= b => (a, b),
            _ => (b, a),
        };
        self.intern(Expr::Binary(BinOp::Mul, lhs, rhs))
    }

    pub fn div(&mut self, a: ExprId, b: ExprId) -> ExprId {
        if let (Some(ca), Some(cb)) = (self.as_const(a), self.as_const(b))
            && cb != 0.0
        {
            let q = ca / cb;
            if q.is_finite() {
                return self.constant(q);
            }
        }
        if self.is_one(b) {
            return a;
        }
        if self.as_const(b) == Some(-1.0) {
            return self.neg(a);
        }
        if self.is_zero(a) && !self.is_zero(b) {
            return self.zero();
        }
        match (self.unwrap_neg(a), self.unwrap_neg(b)) {
            (Some(na), Some(nb)) => return self.div(na, nb),
            (Some(na), None) => {
                let q = self.div(na, b);
                return self.neg(q);
            }
            (None, Some(nb)) => {
                let q = self.div(a, nb);
                return self.neg(q);
            }
            (None, None) => {}
        }
        // (c1 * x) / c2 = (c1 / c2) * x for nonzero constant c2
        if let Some(c2) = self.as_const(b)
            && c2 != 0.0
        {
            let (c1, x) = self.split_const_mul(a);
            if x != a && (c1 / c2).is_finite() {
                let c = self.constant(c1 / c2);
                return self.mul(c, x);
            }
        }
        self.intern(Expr::Binary(BinOp::Div, a, b))
    }

    pub fn min(&mut self, a: ExprId, b: ExprId) -> ExprId {
        if let (Some(ca), Some(cb)) = (self.as_const(a), self.as_const(b)) {
            return self.constant(ca.min(cb));
        }
        if a == b {
            return a;
        }
        let (lhs, rhs) = if a <= b { (a, b) } else { (b, a) };
        self.intern(Expr::Binary(BinOp::Min, lhs, rhs))
    }

    pub fn max(&mut self, a: ExprId, b: ExprId) -> ExprId {
        if let (Some(ca), Some(cb)) = (self.as_const(a), self.as_const(b)) {
            return self.constant(ca.max(cb));
        }
        if a == b {
            return a;
        }
        let (lhs, rhs) = if a <= b { (a, b) } else { (b, a) };
        self.intern(Expr::Binary(BinOp::Max, lhs, rhs))
    }

    pub fn powi(&mut self, base: ExprId, exp: i32) -> ExprId {
        match exp {
            0 => return self.one(),
            1 => return base,
            -1 => {
                let one = self.one();
                return self.div(one, base);
            }
            _ => {}
        }
        if let Some(c) = self.as_const(base) {
            let v = c.powi(exp);
            if v.is_finite() {
                return self.constant(v);
            }
        }
        if let Expr::PowI(inner, m) = *self.node(base)
            && let Some(prod) = m.checked_mul(exp)
        {
            return self.powi(inner, prod);
        }
        if exp == 2 {
            return self.mul(base, base);
        }
        self.intern(Expr::PowI(base, exp))
    }

    pub fn sqr(&mut self, a: ExprId) -> ExprId {
        self.mul(a, a)
    }

    pub fn select(
        &mut self,
        op: CmpOp,
        lhs: ExprId,
        rhs: ExprId,
        then_expr: ExprId,
        else_expr: ExprId,
    ) -> ExprId {
        if then_expr == else_expr {
            return then_expr;
        }
        if let (Some(a), Some(b)) = (self.as_const(lhs), self.as_const(rhs)) {
            return if op.eval(a, b) { then_expr } else { else_expr };
        }
        self.intern(Expr::Select {
            op,
            lhs,
            rhs,
            then_expr,
            else_expr,
        })
    }

    /// Sum of expressions (returns `0.0` for empty slice).
    pub fn sum(&mut self, terms: &[ExprId]) -> ExprId {
        let mut acc = self.zero();
        for &t in terms {
            acc = self.add(acc, t);
        }
        acc
    }

    /// 3D dot product.
    pub fn dot3(&mut self, a: [ExprId; 3], b: [ExprId; 3]) -> ExprId {
        let p0 = self.mul(a[0], b[0]);
        let p1 = self.mul(a[1], b[1]);
        let p2 = self.mul(a[2], b[2]);
        let s01 = self.add(p0, p1);
        self.add(s01, p2)
    }

    /// 4D dot product.
    pub fn dot4(&mut self, a: [ExprId; 4], b: [ExprId; 4]) -> ExprId {
        let p0 = self.mul(a[0], b[0]);
        let p1 = self.mul(a[1], b[1]);
        let p2 = self.mul(a[2], b[2]);
        let p3 = self.mul(a[3], b[3]);
        let s01 = self.add(p0, p1);
        let s23 = self.add(p2, p3);
        self.add(s01, s23)
    }

    /// Checks node count and maximum DAG depth across `roots` against `limits`
    /// (TODO D19.4).
    pub fn check_limits(
        &self,
        roots: &[ExprId],
        limits: CompileLimits,
    ) -> Result<(), CompileError> {
        if self.nodes.len() > limits.max_nodes {
            return Err(CompileError::NodeLimitExceeded {
                nodes: self.nodes.len(),
                limit: limits.max_nodes,
            });
        }
        let mut depths: HashMap<ExprId, usize> = HashMap::new();
        for &root in roots {
            let d = self.depth_of(root, &mut depths);
            if d > limits.max_depth {
                return Err(CompileError::DepthLimitExceeded {
                    depth: d,
                    limit: limits.max_depth,
                });
            }
        }
        Ok(())
    }

    fn depth_of(&self, id: ExprId, memo: &mut HashMap<ExprId, usize>) -> usize {
        if let Some(&d) = memo.get(&id) {
            return d;
        }
        let d = match *self.node(id) {
            Expr::Const(_) | Expr::Coord(_) | Expr::Momentum(_) | Expr::Param(_) => 1,
            Expr::LetRef(lid) => {
                let val = self.let_binding(lid).value();
                1 + self.depth_of(val, memo)
            }
            Expr::Unary(_, a) | Expr::PowI(a, _) => 1 + self.depth_of(a, memo),
            Expr::Binary(_, a, b) => 1 + self.depth_of(a, memo).max(self.depth_of(b, memo)),
            Expr::Select {
                lhs,
                rhs,
                then_expr,
                else_expr,
                ..
            } => {
                let c = self.depth_of(lhs, memo).max(self.depth_of(rhs, memo));
                let b = self
                    .depth_of(then_expr, memo)
                    .max(self.depth_of(else_expr, memo));
                1 + c.max(b)
            }
        };
        memo.insert(id, d);
        d
    }
}

impl fmt::Display for Coord {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.name())
    }
}

impl fmt::Display for Momentum {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.name())
    }
}
