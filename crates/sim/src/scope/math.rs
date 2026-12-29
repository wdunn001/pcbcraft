//! Math channel expression tree and placeholder evaluator.
//!
//! # Rules
//! - Expressions are typed in this enum tree.
//! - Fill-in evaluation returns `not built yet: SIM-3-09`.

/// One math expression over scope channels.
#[derive(Clone, Debug, PartialEq)]
pub enum MathExpr {
    /// Raw channel by zero-based index.
    Channel(usize),
    /// Channel difference `a - b`.
    Diff(usize, usize),
    /// Addition of two subexpressions.
    Add(Box<MathExpr>, Box<MathExpr>),
    /// Subtraction of two subexpressions.
    Sub(Box<MathExpr>, Box<MathExpr>),
    /// Multiplication of two subexpressions.
    Mul(Box<MathExpr>, Box<MathExpr>),
    /// Division of two subexpressions.
    Div(Box<MathExpr>, Box<MathExpr>),
}

/// Evaluate one math expression against channel samples.
pub fn math_channel(channels: &[Vec<f64>], expr: &MathExpr) -> Result<Vec<f64>, String> {
    let _ = (channels, expr);
    Err("not built yet: SIM-3-09".to_string())
}
