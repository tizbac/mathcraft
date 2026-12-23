//! Basic symbolic Laplace and inverse Laplace transforms.

use crate::ast::{Expr, call, num, sym};
use crate::calculus::linear_in;
use crate::simplify::{make_div, make_neg, simplify, simplify_add, simplify_mul, simplify_pow};

fn factorial(n: i128) -> Result<i128, String> {
    if n < 0 || n > 24 {
        return Err("laplace: power is too large".to_string());
    }
    let mut value = 1i128;
    for k in 2..=n {
        value = value
            .checked_mul(k)
            .ok_or_else(|| "laplace: factorial overflow".to_string())?;
    }
    Ok(value)
}

fn exp_argument(e: &Expr) -> Option<&Expr> {
    match e {
        Expr::Call(name, args) if name.eq_ignore_ascii_case("exp") && args.len() == 1 => {
            Some(&args[0])
        }
        Expr::Pow(base, exponent) if matches!(&**base, Expr::Sym(s) if s == "%e" || s == "e") => {
            Some(exponent)
        }
        _ => None,
    }
}

fn t_power(e: &Expr, t: &str) -> Option<i128> {
    match e {
        Expr::Sym(name) if name == t => Some(1),
        Expr::Pow(base, exponent) if matches!(&**base, Expr::Sym(name) if name == t) => {
            let n = exponent.as_int()?;
            if n >= 0 { Some(n) } else { None }
        }
        _ => None,
    }
}

fn split_factors(term: &Expr, var: &str) -> (Expr, Vec<Expr>) {
    let mut constant = num(1);
    let mut dependent = Vec::new();
    match term {
        Expr::Mul(items) => {
            for item in items {
                if item.contains_var(var) {
                    dependent.push(item.clone());
                } else {
                    constant = simplify_mul(vec![constant, item.clone()]);
                }
            }
        }
        other => {
            if other.contains_var(var) {
                dependent.push(other.clone());
            } else {
                constant = other.clone();
            }
        }
    }
    (simplify(&constant), dependent)
}

fn linear_argument(e: &Expr, t: &str) -> Result<(Expr, Expr), String> {
    let (a, b) = linear_in(e, t)
        .ok_or_else(|| "laplace: expected a linear function of the transform variable".to_string())?;
    if a.contains_var(t) || b.contains_var(t) {
        return Err("laplace: expected a linear function of the transform variable".to_string());
    }
    Ok((simplify(&a), simplify(&b)))
}

fn laplace_factor(factor: &Expr, t: &str, s: &str) -> Result<Expr, String> {
    let sv = sym(s);
    if let Some(n) = t_power(factor, t) {
        if n == 0 {
            return Ok(simplify(&make_div(num(1), sv)));
        }
        return Ok(simplify(&make_div(
            num(factorial(n)?),
            simplify_pow(sv, num(n + 1)),
        )));
    }
    if let Some(argument) = exp_argument(factor) {
        let (a, b) = linear_argument(argument, t)?;
        let exp_b = if b.is_zero() {
            num(1)
        } else {
            simplify(&call("exp", vec![b]))
        };
        let denominator = simplify_add(vec![sv, make_neg(a)]);
        return Ok(simplify(&simplify_mul(vec![
            exp_b,
            make_div(num(1), denominator),
        ])));
    }
    if let Expr::Call(name, args) = factor {
        if args.len() == 1 {
            let lname = name.to_ascii_lowercase();
            if matches!(
                lname.as_str(),
                "sin" | "cos" | "sinh" | "cosh"
            ) {
                let (a, b) = linear_argument(&args[0], t)?;
                if !b.is_zero() || a.is_zero() {
                    return Err(
                        "laplace: only sin/cos/sinh/cosh of a*t with nonzero a are supported"
                            .to_string(),
                    );
                }
                let a2 = simplify_pow(a.clone(), num(2));
                let s2 = simplify_pow(sv.clone(), num(2));
                let hyperbolic = lname == "sinh" || lname == "cosh";
                let denominator = if hyperbolic {
                    simplify_add(vec![s2, make_neg(a2)])
                } else {
                    simplify_add(vec![s2, a2])
                };
                let numerator = match lname.as_str() {
                    "sin" | "sinh" => a,
                    _ => sv,
                };
                return Ok(simplify(&make_div(numerator, denominator)));
            }
        }
    }
    Err(format!(
        "laplace: do not know the transform of {}",
        crate::format::plain(factor)
    ))
}

fn laplace_term(term: &Expr, t: &str, s: &str) -> Result<Expr, String> {
    let (constant, dependent) = split_factors(term, t);
    if dependent.is_empty() {
        return Ok(simplify(&make_div(constant, sym(s))));
    }
    if dependent.len() == 1 {
        let transformed = laplace_factor(&dependent[0], t, s)?;
        return Ok(simplify(&simplify_mul(vec![constant, transformed])));
    }
    // Handle t^n * exp(a*t + b).
    let mut t_exp: Option<i128> = None;
    let mut exp_arg: Option<Expr> = None;
    for factor in &dependent {
        if let Some(n) = t_power(factor, t) {
            if t_exp.is_some() {
                return Err("laplace: product has multiple powers of the variable".to_string());
            }
            t_exp = Some(n);
        } else if let Some(argument) = exp_argument(factor) {
            if exp_arg.is_some() {
                return Err("laplace: product has multiple exponential factors".to_string());
            }
            exp_arg = Some(argument.clone());
        } else {
            return Err("laplace: product form is not supported".to_string());
        }
    }
    match (t_exp, exp_arg) {
        (Some(n), Some(argument)) => {
            let (a, b) = linear_argument(&argument, t)?;
            let exp_b = if b.is_zero() {
                num(1)
            } else {
                simplify(&call("exp", vec![b]))
            };
            let denominator = simplify_add(vec![sym(s), make_neg(a)]);
            let transformed = simplify(&make_div(
                num(factorial(n)?),
                simplify_pow(denominator, num(n + 1)),
            ));
            Ok(simplify(&simplify_mul(vec![
                constant,
                exp_b,
                transformed,
            ])))
        }
        _ => Err("laplace: product form is not supported".to_string()),
    }
}

fn laplace_expr(expr: &Expr, t: &str, s: &str) -> Result<Expr, String> {
    match expr {
        Expr::Add(items) => {
            let mut out = Vec::with_capacity(items.len());
            for item in items {
                out.push(laplace_expr(item, t, s)?);
            }
            Ok(simplify_add(out))
        }
        other => laplace_term(other, t, s),
    }
}

/// Compute the Laplace transform of `expr` from `t` to `s`.
pub fn laplace(expr: &Expr, t: &str, s: &str) -> Result<Expr, String> {
    if !expr.contains_var(t) {
        return Ok(simplify(&make_div(expr.clone(), sym(s))));
    }
    laplace_expr(expr, t, s)
}

fn inverse_factor(factor: &Expr, s: &str, t: &str) -> Result<Option<Expr>, String> {
    let Expr::Pow(base, exponent) = factor else {
        return Ok(None);
    };
    let n = match exponent.as_int() {
        Some(n) if n <= 0 => -n,
        _ => return Ok(None),
    };
    if n == 0 {
        return Ok(Some(num(1)));
    }
    if n == 1 {
        if let Some((a, b)) = linear_in(base, s) {
            if !a.contains_var(s) && !b.contains_var(s) && !a.is_zero() {
                let root = simplify(&make_div(make_neg(b), a.clone()));
                let scale = simplify_pow(a, num(-1));
                let exponential = simplify(&call("exp", vec![
                    simplify_mul(vec![root, sym(t)])
                ]));
                return Ok(Some(simplify(&simplify_mul(vec![
                    scale,
                    exponential,
                ]))));
            }
        }
        // Quadratic denominator s^2 + A and no numerator s (constant B is outside).
        if let Some((rest, _)) = quadratic_rest(base, s) {
            let (sin_like, a) = trig_part(&rest, s)?;
            let scale = simplify_pow(a.clone(), num(-1));
            let oscillation = if sin_like {
                call("sin", vec![simplify_mul(vec![a, sym(t)])])
            } else {
                call("sinh", vec![simplify_mul(vec![a, sym(t)])])
            };
            return Ok(Some(simplify(&simplify_mul(vec![scale, oscillation]))));
        }
    }
    if let Some((a, b)) = linear_in(base, s) {
        if a.contains_var(s) || b.contains_var(s) || a.is_zero() {
            return Ok(None);
        }
        let root = simplify(&make_div(make_neg(b), a.clone()));
        let scale = simplify_pow(a, num(-n));
        let poly = make_div(
            simplify_pow(sym(t), num(n - 1)),
            num(factorial(n - 1)?),
        );
        let exponential = simplify(&call("exp", vec![
            simplify_mul(vec![root, sym(t)])
        ]));
        return Ok(Some(simplify(&simplify_mul(vec![
            scale,
            poly,
            exponential,
        ]))));
    }
    Ok(None)
}

fn quadratic_rest(base: &Expr, s: &str) -> Option<(Expr, Expr)> {
    let Expr::Add(items) = base else {
        return None;
    };
    let mut rest: Option<Expr> = None;
    for item in items {
        let is_s2 = matches!(item, Expr::Pow(inner, exponent)
            if matches!(&**inner, Expr::Sym(name) if name == s) && exponent.as_int() == Some(2));
        if is_s2 {
            continue;
        }
        if item.contains_var(s) {
            return None;
        }
        rest = Some(match rest {
            Some(existing) => simplify_add(vec![existing, item.clone()]),
            None => item.clone(),
        });
    }
    rest.map(|rest| (simplify(&rest), sym(s)))
}

fn trig_part(rest: &Expr, _s: &str) -> Result<(bool, Expr), String> {
    let negative = rest.as_rational().is_some_and(|(n, _)| n < 0);
    let magnitude = if negative {
        simplify(&make_neg(rest.clone()))
    } else {
        rest.clone()
    };
    let a = simplify_pow(magnitude, crate::ast::rat(1, 2));
    Ok((!negative, a))
}

fn inverse_term(term: &Expr, s: &str, t: &str) -> Result<Expr, String> {
    let (constant, dependent) = split_factors(term, s);
    if dependent.is_empty() {
        return Err("ilaplace: constant terms need a Dirac delta and are not supported".to_string());
    }
    if dependent.len() == 1 {
        let factor = dependent[0].clone();
        // Handle s/(s^2 + A) by moving the s numerator into the quadratic check.
        if matches!(&factor, Expr::Sym(name) if name == s) {
            return Err("ilaplace: single s powers are not supported".to_string());
        }
        if let Some(result) = inverse_factor(&factor, s, t)? {
            return Ok(simplify(&simplify_mul(vec![constant, result])));
        }
        // s / (s^2 + A)
        let Expr::Pow(base, exponent) = &factor else {
            return Err(format!(
                "ilaplace: do not know the inverse transform of {}",
                crate::format::plain(term)
            ));
        };
        if exponent.as_int() == Some(-1) {
            if let Some((rest, _)) = quadratic_rest(base, s) {
                if constant == sym(s) {
                    let negative = rest.as_rational().is_some_and(|(n, _)| n < 0);
                    let magnitude = if negative {
                        simplify(&make_neg(rest))
                    } else {
                        rest
                    };
                    let a = simplify_pow(magnitude, crate::ast::rat(1, 2));
                    let oscillation = if negative {
                        call("cosh", vec![simplify_mul(vec![a, sym(t)])])
                    } else {
                        call("cos", vec![simplify_mul(vec![a, sym(t)])])
                    };
                    return Ok(simplify(&oscillation));
                }
            }
        }
        return Err(format!(
            "ilaplace: do not know the inverse transform of {}",
            crate::format::plain(term)
        ));
    }
    // A product with a single s numerator and a quadratic denominator: s/(s^2+A).
    if dependent.len() == 2 && constant.is_one() {
        let s_count = dependent
            .iter()
            .filter(|factor| matches!(factor, Expr::Sym(name) if name == s))
            .count();
        if s_count == 1 {
            if let Some(factor) = dependent
                .iter()
                .find(|factor| !matches!(factor, Expr::Sym(name) if name == s))
            {
                let Expr::Pow(base, exponent) = factor else {
                    return Err("ilaplace: unsupported product".to_string());
                };
                if exponent.as_int() == Some(-1) {
                    if let Some((rest, _)) = quadratic_rest(base, s) {
                        let negative = rest.as_rational().is_some_and(|(n, _)| n < 0);
                        let magnitude = if negative {
                            simplify(&make_neg(rest))
                        } else {
                            rest
                        };
                        let a = simplify_pow(magnitude, crate::ast::rat(1, 2));
                        let oscillation = if negative {
                            call("cosh", vec![simplify_mul(vec![a, sym(t)])])
                        } else {
                            call("cos", vec![simplify_mul(vec![a, sym(t)])])
                        };
                        return Ok(simplify(&oscillation));
                    }
                }
            }
        }
    }
    Err(format!(
        "ilaplace: do not know the inverse transform of {}",
        crate::format::plain(term)
    ))
}

fn inverse_expr(expr: &Expr, s: &str, t: &str) -> Result<Expr, String> {
    match expr {
        Expr::Add(items) => {
            let mut out = Vec::with_capacity(items.len());
            for item in items {
                out.push(inverse_expr(item, s, t)?);
            }
            Ok(simplify_add(out))
        }
        other => inverse_term(other, s, t),
    }
}

/// Compute the inverse Laplace transform of `expr` from `s` to `t`.
pub fn ilaplace(expr: &Expr, s: &str, t: &str) -> Result<Expr, String> {
    inverse_expr(expr, s, t)
}
