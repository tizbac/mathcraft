//! Numerical root finding for explicit user commands (`nsolve`, `find_root`).

use crate::ast::{Expr, flo};
use crate::calculus::differentiate;
use crate::simplify::numeric_eval_with;

fn evaluate(field: &Expr, var: &str, value: f64) -> Option<f64> {
    numeric_eval_with(field, &[(var, value)]).filter(|v| v.is_finite())
}

pub fn newton(field: &Expr, var: &str, guess: f64) -> Result<f64, String> {
    if !guess.is_finite() {
        return Err("nsolve: starting guess must be finite".to_string());
    }
    let derivative = differentiate(field, var).ok();
    let mut x = guess;
    for _ in 0..100 {
        let fx = evaluate(field, var, x)
            .ok_or_else(|| format!("nsolve: expression is not finite at {x}"))?;
        if fx.abs() < 1e-13 {
            return Ok(x);
        }
        let dfx = derivative
            .as_ref()
            .and_then(|d| evaluate(d, var, x))
            .or_else(|| {
                let h = 1e-6 * (1.0 + x.abs());
                Some((evaluate(field, var, x + h)? - evaluate(field, var, x - h)?) / (2.0 * h))
            })
            .filter(|v| v.is_finite());
        let Some(dfx) = dfx else {
            return Err("nsolve: derivative is not finite".to_string());
        };
        if dfx.abs() < 1e-14 {
            return Err(format!("nsolve: zero derivative at x = {x}"));
        }
        let next = x - fx / dfx;
        if !next.is_finite() {
            return Err(format!("nsolve: iteration diverged from x = {x}"));
        }
        if (next - x).abs() <= 1e-13 * (1.0 + next.abs()) {
            return Ok(next);
        }
        x = next;
    }
    Err(format!("nsolve: did not converge from x = {guess}"))
}

pub fn bisection(field: &Expr, var: &str, mut a: f64, mut b: f64) -> Result<f64, String> {
    if !a.is_finite() || !b.is_finite() {
        return Err("find_root: interval bounds must be finite".to_string());
    }
    if a == b {
        return Err("find_root: interval endpoints must differ".to_string());
    }
    if a > b {
        std::mem::swap(&mut a, &mut b);
    }
    let mut fa = evaluate(field, var, a)
        .ok_or_else(|| format!("find_root: expression is not finite at x = {a}"))?;
    let fb = evaluate(field, var, b)
        .ok_or_else(|| format!("find_root: expression is not finite at x = {b}"))?;
    if fa == 0.0 {
        return Ok(a);
    }
    if fb == 0.0 {
        return Ok(b);
    }
    if fa * fb > 0.0 {
        return Err("find_root: interval does not bracket a root".to_string());
    }
    for _ in 0..200 {
        let mid = a + (b - a) * 0.5;
        let fm = evaluate(field, var, mid)
            .ok_or_else(|| format!("find_root: expression is not finite at x = {mid}"))?;
        if fm == 0.0 || (b - a).abs() <= 1e-14 * (1.0 + mid.abs()) {
            return Ok(mid);
        }
        if fa * fm < 0.0 {
            b = mid;
            // fb is not needed below.
        } else {
            a = mid;
            fa = fm;
        }
    }
    Ok(a + (b - a) * 0.5)
}

pub fn numeric_number(value: f64) -> Expr {
    flo(value)
}
