//! Compact S-expression rendering of the syntax tree, without source locations.
//! Used by tests (`(:= a (+ 1 (* 2 3)))` reads better than nested structs) and for debugging.

use crate::ast::*;

pub fn program(p: &Program) -> String {
    let mut parts: Vec<String> = p.decls.iter().map(decl).collect();
    parts.extend(p.body.iter().map(stmt));
    parts.join(" ")
}

pub fn decl(d: &Decl) -> String {
    match d {
        Decl::Var(vars) => list(
            "var",
            vars.iter()
                .map(|v| format!("({} : {})", v.names.join(" "), type_ref(&v.ty))),
        ),
        Decl::Const(cs) => list(
            "const",
            cs.iter()
                .map(|c| format!("({} {})", c.name, expr(&c.value))),
        ),
        Decl::Routine(r) => {
            let kind = match r.kind {
                RoutineKind::Procedure => "procedure",
                RoutineKind::Function => "function",
            };
            let params = r.params.iter().map(|p| {
                format!(
                    "({}{} : {})",
                    if p.by_ref { "var " } else { "" },
                    p.names.join(" "),
                    p.ty
                )
            });
            let mut head = format!(
                "({kind} {} ({})",
                r.name,
                params.collect::<Vec<_>>().join(" ")
            );
            if let Some(t) = &r.result {
                head.push_str(&format!(" : {t}"));
            }
            for d in &r.decls {
                head.push(' ');
                head.push_str(&decl(d));
            }
            head.push_str(&format!(" {})", list("begin", r.body.iter().map(stmt))));
            head
        }
    }
}

fn type_ref(t: &TypeRef) -> String {
    match t {
        TypeRef::Named(n) => n.clone(),
        TypeRef::Array { low, high, element } => {
            format!("(array {} {} {element})", expr(low), expr(high))
        }
    }
}

pub fn stmt(s: &Stmt) -> String {
    match &s.kind {
        StmtKind::Assign { target, value } => {
            format!("(:= {} {})", self::target(target), expr(value))
        }
        StmtKind::Call { name, args } => list(&format!("call {name}"), args.iter().map(expr)),
        StmtKind::Block(body) => list("begin", body.iter().map(stmt)),
        StmtKind::If {
            condition,
            then_branch,
            else_branch,
        } => match else_branch {
            Some(e) => format!("(if {} {} {})", expr(condition), stmt(then_branch), stmt(e)),
            None => format!("(if {} {})", expr(condition), stmt(then_branch)),
        },
        StmtKind::While { condition, body } => {
            format!("(while {} {})", expr(condition), stmt(body))
        }
        StmtKind::For {
            variable,
            from,
            to,
            body,
        } => {
            format!(
                "(for {variable} {} {} {})",
                expr(from),
                expr(to),
                stmt(body)
            )
        }
        StmtKind::Repeat { body, until } => {
            let mut parts: Vec<String> = body.iter().map(stmt).collect();
            parts.push(format!("until {}", expr(until)));
            list("repeat", parts.into_iter())
        }
        StmtKind::Case {
            subject,
            arms,
            otherwise,
        } => {
            let mut parts: Vec<String> = arms
                .iter()
                .map(|a| {
                    format!(
                        "(({}) {})",
                        a.labels.iter().map(expr).collect::<Vec<_>>().join(" "),
                        stmt(&a.body)
                    )
                })
                .collect();
            if let Some(o) = otherwise {
                parts.push(format!("(else {})", stmt(o)));
            }
            list(&format!("case {}", expr(subject)), parts.into_iter())
        }
        StmtKind::Empty => "()".into(),
    }
}

fn target(t: &Target) -> String {
    match t {
        Target::Variable(n) => n.clone(),
        Target::Element(n, i) => format!("(at {n} {})", expr(i)),
    }
}

pub fn expr(e: &Expr) -> String {
    match &e.kind {
        ExprKind::Number(n) => n.to_string(),
        ExprKind::Str(s) => format!("{s:?}"),
        ExprKind::CharCode(c) => format!("\\{c}"),
        ExprKind::ParamWord(n) => format!("${n}"),
        ExprKind::ParamRest(n) => format!("*{n}"),
        ExprKind::Name(n) => n.clone(),
        ExprKind::Element(n, i) => format!("(at {n} {})", expr(i)),
        ExprKind::Call(n, args) => list(&format!("call {n}"), args.iter().map(expr)),
        ExprKind::Unary(op, x) => {
            let op = match op {
                UnaryOp::Negate => "neg",
                UnaryOp::Plus => "pos",
                UnaryOp::Not => "not",
                UnaryOp::BitNot => "bitnot",
            };
            format!("({op} {})", expr(x))
        }
        ExprKind::Binary(op, a, b) => format!("({} {} {})", binary_op(*op), expr(a), expr(b)),
        ExprKind::Omitted => "_".into(),
    }
}

fn binary_op(op: BinaryOp) -> &'static str {
    use BinaryOp::*;
    match op {
        Add => "+",
        Subtract => "-",
        Multiply => "*",
        Divide => "/",
        Power => "^",
        Mod => "mod",
        Shl => "shl",
        Shr => "shr",
        BitAnd => "bitand",
        BitOr => "bitor",
        BitXor => "bitxor",
        Equal => "=",
        NotEqual => "<>",
        Less => "<",
        LessEqual => "<=",
        Greater => ">",
        GreaterEqual => ">=",
        And => "and",
        Or => "or",
        Xor => "xor",
    }
}

/// `(head item item …)`, or `(head)` when there are no items.
fn list(head: &str, items: impl Iterator<Item = String>) -> String {
    let items: Vec<String> = items.collect();
    if items.is_empty() {
        format!("({head})")
    } else {
        format!("({head} {})", items.join(" "))
    }
}
