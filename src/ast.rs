//! The PIL syntax tree. Immutable values produced by the parser.
//!
//! The grammar is the union of every PIRCH dialect:
//! 0.82–0.92 scripts are plain statement lists with no declarations; `procedure` arrived in
//! 0.87/0.92; `var`, `array`, `function`, `case` and `repeat` in the 1.0 beta; `const` in PIRCH98.

use crate::token::Location;

/// A whole script.
#[derive(Debug, Clone, PartialEq)]
pub struct Program {
    /// Declarations (`var`, `const`, `procedure`, `function`) in source order.
    pub decls: Vec<Decl>,
    /// The main statements: the main `begin … end` block's contents, or the top-level
    /// statement list of an older script without one.
    pub body: Vec<Stmt>,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Decl {
    Var(Vec<VarDecl>),
    Const(Vec<ConstDecl>),
    Routine(Routine),
}

#[derive(Debug, Clone, PartialEq)]
pub struct VarDecl {
    pub names: Vec<String>,
    pub ty: TypeRef,
    pub location: Location,
}

#[derive(Debug, Clone, PartialEq)]
pub struct ConstDecl {
    pub name: String,
    pub value: Expr,
    pub location: Location,
}

/// A type in a declaration. Names (`value`, `string`, `integer`, `variant`, …) are kept as
/// written and resolved by the interpreter.
#[derive(Debug, Clone, PartialEq)]
pub enum TypeRef {
    Named(String),
    Array {
        low: Expr,
        high: Expr,
        element: String,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RoutineKind {
    Procedure,
    Function,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Routine {
    pub kind: RoutineKind,
    pub name: String,
    pub params: Vec<Param>,
    /// The result type, for functions.
    pub result: Option<String>,
    pub decls: Vec<Decl>,
    pub body: Vec<Stmt>,
    pub location: Location,
}

/// One parameter group, e.g. `var a, b : value`.
#[derive(Debug, Clone, PartialEq)]
pub struct Param {
    pub by_ref: bool,
    pub names: Vec<String>,
    pub ty: String,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Stmt {
    pub kind: StmtKind,
    pub location: Location,
}

#[derive(Debug, Clone, PartialEq)]
pub enum StmtKind {
    Assign {
        target: Target,
        value: Expr,
    },
    /// A procedure call, with or without parentheses (`halt;`, `breathe;`).
    Call {
        name: String,
        args: Vec<Expr>,
    },
    Block(Vec<Stmt>),
    If {
        condition: Expr,
        then_branch: Box<Stmt>,
        else_branch: Option<Box<Stmt>>,
    },
    While {
        condition: Expr,
        body: Box<Stmt>,
    },
    For {
        variable: String,
        from: Expr,
        to: Expr,
        body: Box<Stmt>,
    },
    Repeat {
        body: Vec<Stmt>,
        until: Expr,
    },
    Case {
        subject: Expr,
        arms: Vec<CaseArm>,
        otherwise: Option<Box<Stmt>>,
    },
    Empty,
}

/// The left-hand side of an assignment.
#[derive(Debug, Clone, PartialEq)]
pub enum Target {
    Variable(String),
    Element(String, Expr),
}

#[derive(Debug, Clone, PartialEq)]
pub struct CaseArm {
    pub labels: Vec<Expr>,
    pub body: Stmt,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Expr {
    pub kind: ExprKind,
    pub location: Location,
}

#[derive(Debug, Clone, PartialEq)]
pub enum ExprKind {
    Number(i64),
    Str(String),
    /// `\N`: the one-character string with code N.
    CharCode(u32),
    /// `$N`: one script parameter.
    ParamWord(u32),
    /// `*N`: script parameters from N to the end.
    ParamRest(u32),
    /// A variable, constant, `$global`, or a function called without parentheses.
    Name(String),
    Element(String, Box<Expr>),
    Call(String, Vec<Expr>),
    Unary(UnaryOp, Box<Expr>),
    Binary(BinaryOp, Box<Expr>, Box<Expr>),
    /// An empty argument, as in `f(a,,b)` or `f(a,)`. PIRCH accepted these; the interpreter
    /// decides what they mean (nothing, for `command` and `writeln`).
    Omitted,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UnaryOp {
    Negate,
    Plus,
    Not,
    BitNot,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BinaryOp {
    Add,
    Subtract,
    Multiply,
    Divide,
    Power,
    Mod,
    Shl,
    Shr,
    BitAnd,
    BitOr,
    BitXor,
    Equal,
    NotEqual,
    Less,
    LessEqual,
    Greater,
    GreaterEqual,
    And,
    Or,
    Xor,
}
