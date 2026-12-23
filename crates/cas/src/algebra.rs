//! Additional Maxima-style transformations: rational combination, trigonometric rewriting,
//! finite limits, Taylor polynomials and polynomial inspection.

use crate::ast::{Expr, call, num, sym};
use crate::calculus::{differentiate, poly_coeffs, substitute_expr};
use crate::simplify::{
    expand, make_add, make_div, make_neg, make_sub, simplify, simplify_add, simplify_call,
    simplify_mul, simplify_pow,
};

/// Combine an expression into one fraction, returning `(numerator, denominator)`.
pub fn together_pair(e: &Expr) -> (Expr, Expr) {
    match e {
        Expr::Add(items) => {
            let mut numerator = num(0);
            let mut denominator = num(1);
            for item in items {
                let (n, d) = together_pair(item);
                let left = simplify_mul(vec![numerator, d.clone()]);
                let right = simplify_mul(vec![n.clone(), denominator.clone()]);
                numerator = simplify_add(vec![left, right]);
                denominator = simplify_mul(vec![denominator, d]);
            }
            (numerator, denominator)
        }
        Expr::Mul(items) => {
            let mut numerator = num(1);
            let mut denominator = num(1);
            for item in items {
                let (n, d) = together_pair(item);
                numerator = simplify_mul(vec![numerator, n]);
                denominator = simplify_mul(vec![denominator, d]);
            }
            (numerator, denominator)
        }
        Expr::Pow(base, exp) => {
            if let Some((en, ed)) = exp.as_rational() {
                if en < 0 && en != i128::MIN {
                    let positive = Expr::Num(-en, ed);
                    let denominator = simplify_pow((**base).clone(), positive);
                    return (num(1), denominator);
                }
            }
            if let Some(k) = exp.as_int() {
                if k > 0 && k <= 8 {
                    let (bn, bd) = together_pair(base);
                    if !bd.is_one() {
                        return (simplify_pow(bn, num(k)), simplify_pow(bd, num(k)));
                    }
                }
            }
            (e.clone(), num(1))
        }
        _ => (simplify(e), num(1)),
    }
}

pub fn ratsimp(e: &Expr) -> Expr {
    let (n, d) = together_pair(e);
    let n = expand(&n);
    let d = expand(&d);
    if d.is_one() {
        simplify(&n)
    } else {
        simplify(&make_div(n, d))
    }
}

pub fn numerator(e: &Expr) -> Expr {
    together_pair(e).0
}

pub fn denominator(e: &Expr) -> Expr {
    together_pair(e).1
}

// ---------------------------------------------------------------------------
// Trigonometric rewriting

fn map_children(e: &Expr, f: &dyn Fn(&Expr) -> Expr) -> Expr {
    match e {
        Expr::Add(items) => simplify_add(items.iter().map(f).collect()),
        Expr::Mul(items) => simplify_mul(items.iter().map(f).collect()),
        Expr::Pow(a, b) => simplify_pow(f(a), f(b)),
        Expr::Dot(a, b) => Expr::Dot(Box::new(f(a)), Box::new(f(b))),
        Expr::Call(name, args) => simplify_call(name, args.iter().map(f).collect()),
        Expr::List(items) => Expr::List(items.iter().map(f).collect()),
        Expr::Matrix(rows) => {
            Expr::Matrix(rows.iter().map(|row| row.iter().map(f).collect()).collect())
        }
        Expr::Eq(a, b) => Expr::Eq(Box::new(f(a)), Box::new(f(b))),
        Expr::Assign(name, rhs) => Expr::Assign(name.clone(), Box::new(f(rhs))),
        Expr::FuncDef(name, params, rhs) => {
            Expr::FuncDef(name.clone(), params.clone(), Box::new(f(rhs)))
        }
        _ => e.clone(),
    }
}

fn trig_square(term: &Expr) -> Option<((i128, i128), String, Expr)> {
    let (coeff, base) = match term {
        Expr::Mul(items) => {
            let mut coeff = (1i128, 1i128);
            let mut rest = Vec::new();
            for item in items {
                match item {
                    Expr::Num(n, d) => {
                        coeff = crate::ast::norm_rat(
                            coeff.0.saturating_mul(*n),
                            coeff.1.saturating_mul(*d),
                        )
                    }
                    _ => rest.push(item.clone()),
                }
            }
            if rest.len() == 1 {
                (coeff, rest.remove(0))
            } else {
                return None;
            }
        }
        Expr::Num(_, _) => return None,
        other => ((1, 1), other.clone()),
    };
    if let Expr::Pow(inner, exp) = base {
        if exp.as_int() == Some(2) {
            if let Expr::Call(name, args) = &*inner {
                if args.len() == 1 && (name == "sin" || name == "cos") {
                    return Some((coeff, name.clone(), args[0].clone()));
                }
            }
        }
    }
    None
}

pub fn trigsimp(e: &Expr) -> Expr {
    let mapped = map_children(e, &trigsimp);
    if let Expr::Add(items) = &mapped {
        let parsed: Vec<_> = items.iter().map(trig_square).collect();
        // sin(u)^2 + cos(u)^2 = 1
        let mut used = vec![false; items.len()];
        let mut out = Vec::new();
        let mut changed = false;
        for i in 0..items.len() {
            if used[i] {
                continue;
            }
            if let Some((ci, name, arg)) = &parsed[i] {
                let wanted = if name == "sin" { "cos" } else { "sin" };
                let mut matched = None;
                for j in (i + 1)..items.len() {
                    if used[j] {
                        continue;
                    }
                    if let Some((cj, name2, arg2)) = &parsed[j] {
                        if name2 == wanted && arg2 == arg && cj == ci {
                            matched = Some(j);
                            break;
                        }
                    }
                }
                if let Some(j) = matched {
                    used[i] = true;
                    used[j] = true;
                    let coeff = Expr::Num(ci.0.max(0), ci.1.abs().max(1));
                    out.push(if ci.0 < 0 { make_neg(coeff) } else { coeff });
                    changed = true;
                    continue;
                }
            }
            used[i] = true;
            out.push(items[i].clone());
        }
        if changed {
            return simplify_add(out);
        }
        // 1 - sin(u)^2 = cos(u)^2, 1 - cos(u)^2 = sin(u)^2
        if let Some(one_at) = items.iter().position(|t| matches!(t, Expr::Num(1, 1))) {
            for i in 0..items.len() {
                if i == one_at {
                    continue;
                }
                if let Some((ci, name, arg)) = &parsed[i] {
                    if ci == &(-1, 1) {
                        let target = if name == "sin" { "cos" } else { "sin" };
                        let replacement = simplify_pow(call(target, vec![arg.clone()]), num(2));
                        let mut out2 = Vec::new();
                        for (k, item) in items.iter().enumerate() {
                            if k != one_at && k != i {
                                out2.push(item.clone());
                            }
                        }
                        out2.push(replacement);
                        return simplify_add(out2);
                    }
                }
            }
        }
    }
    mapped
}

fn split_angle(arg: &Expr) -> Option<(Expr, Expr)> {
    match arg {
        Expr::Add(items) if items.len() >= 2 => {
            let first = items[0].clone();
            let rest = if items.len() == 2 {
                items[1].clone()
            } else {
                Expr::Add(items[1..].to_vec())
            };
            Some((first, rest))
        }
        _ => None,
    }
}

fn integer_factor(arg: &Expr) -> Option<(i128, Expr)> {
    match arg {
        Expr::Mul(items) => {
            let mut n = 1i128;
            let mut rest = Vec::new();
            for item in items {
                if let Some(k) = item.as_int() {
                    n = n.checked_mul(k)?;
                } else {
                    rest.push(item.clone());
                }
            }
            if rest.is_empty() {
                None
            } else {
                let u = if rest.len() == 1 {
                    rest.remove(0)
                } else {
                    Expr::Mul(rest)
                };
                Some((n, u))
            }
        }
        _ => None,
    }
}

fn sin_cos_multiple(n: i128, u: &Expr) -> (Expr, Expr) {
    if n <= 1 {
        return (
            simplify_call("sin", vec![u.clone()]),
            simplify_call("cos", vec![u.clone()]),
        );
    }
    let (sn, cn) = sin_cos_multiple(n - 1, u);
    let su = simplify_call("sin", vec![u.clone()]);
    let cu = simplify_call("cos", vec![u.clone()]);
    let sin_n = simplify_add(vec![
        simplify_mul(vec![sn.clone(), cu.clone()]),
        simplify_mul(vec![cn.clone(), su]),
    ]);
    let cos_n = simplify_add(vec![
        simplify_mul(vec![cn, cu]),
        simplify_mul(vec![num(-1), sn, simplify_call("sin", vec![u.clone()])]),
    ]);
    (sin_n, cos_n)
}

fn trigexpand_apply(name: &str, arg: &Expr) -> Expr {
    match name {
        "sin" | "cos" => {
            if let Some((a, b)) = split_angle(arg) {
                let sa = simplify_call("sin", vec![a.clone()]);
                let ca = simplify_call("cos", vec![a.clone()]);
                let sb = trigexpand_apply("sin", &b);
                let cb = trigexpand_apply("cos", &b);
                return if name == "sin" {
                    simplify_add(vec![simplify_mul(vec![sa, cb]), simplify_mul(vec![ca, sb])])
                } else {
                    simplify_add(vec![
                        simplify_mul(vec![ca, cb]),
                        simplify_mul(vec![num(-1), sa, sb]),
                    ])
                };
            }
            if let Some((n, u)) = integer_factor(arg) {
                if n.abs() > 1 && n.abs() <= 12 {
                    let (s, c) = sin_cos_multiple(n.abs(), &u);
                    let val = if name == "sin" { s } else { c };
                    return if n < 0 && name == "sin" {
                        make_neg(val)
                    } else {
                        val
                    };
                }
            }
            call(name, vec![arg.clone()])
        }
        "tan" => {
            let s = trigexpand_apply("sin", arg);
            let c = trigexpand_apply("cos", arg);
            make_div(s, c)
        }
        _ => call(name, vec![arg.clone()]),
    }
}

pub fn trigexpand(e: &Expr) -> Expr {
    let expanded = match e {
        Expr::Call(name, args) if args.len() == 1 => {
            let lname = name.to_ascii_lowercase();
            let inner = trigexpand(&args[0]);
            match lname.as_str() {
                "sin" | "cos" | "tan" => trigexpand_apply(&lname, &inner),
                _ => simplify_call(name, vec![inner]),
            }
        }
        _ => map_children(e, &trigexpand),
    };
    expand(&expanded)
}

// ---------------------------------------------------------------------------
// Limits and Taylor series

pub fn limit_expr(e: &Expr, var: &str, point: &Expr) -> Result<Expr, String> {
    let mut expr = simplify(e);
    let var_expr = sym(var);
    if !expr.contains_var(var) {
        return Ok(expr);
    }
    for _ in 0..8 {
        if matches!(point, Expr::Sym(s) if s == "inf" || s == "minf") {
            // Polynomial/rational leading-term rule.
            let sign = if matches!(point, Expr::Sym(s) if s == "minf") {
                -1
            } else {
                1
            };
            let (n_expr, d_expr) = together_pair(&expr);
            let nc = poly_coeffs(&n_expr, var)
                .ok_or_else(|| "limit: unsupported expression".to_string())?;
            let dc = poly_coeffs(&d_expr, var)
                .ok_or_else(|| "limit: unsupported expression".to_string())?;
            let nt = nc.last().cloned().unwrap_or_else(|| num(0));
            let dt = dc.last().cloned().unwrap_or_else(|| num(1));
            let mut n_deg = nc.len().saturating_sub(1);
            let d_deg = dc.len().saturating_sub(1);
            let mut lead = make_div(nt, dt);
            if sign < 0 && n_deg > d_deg {
                lead = make_neg(lead);
            }
            if n_deg == d_deg {
                return Ok(simplify(&lead));
            }
            if n_deg < d_deg {
                return Ok(num(0));
            }
            let _ = &mut n_deg;
            if matches!(point, Expr::Sym(s) if s == "inf") {
                return Ok(Expr::Sym("inf".to_string()));
            }
            return Ok(Expr::Sym("minf".to_string()));
        }
        let (num, den) = together_pair(&expr);
        let n_at = simplify(&substitute_expr(&num, &var_expr, point));
        let d_at = simplify(&substitute_expr(&den, &var_expr, point));
        if d_at.is_zero() {
            if n_at.is_zero() {
                let dn = differentiate(&num, var)?;
                let dd = differentiate(&den, var)?;
                if dd.is_zero() {
                    return Err("limit: indeterminate form".to_string());
                }
                expr = make_div(dn, dd);
                continue;
            }
            return Err("limit: division by zero".to_string());
        }
        let value = simplify(&make_div(n_at, d_at));
        return Ok(value);
    }
    Err("limit: could not determine a finite limit".to_string())
}

pub fn taylor(e: &Expr, var: &str, point: &Expr, order: i128) -> Result<Expr, String> {
    if order < 0 || order > 40 {
        return Err("taylor: order must be between 0 and 40".to_string());
    }
    let delta = make_sub(sym(var), point.clone());
    let mut current = simplify(e);
    let mut terms = Vec::new();
    let mut factorial: i128 = 1;
    for k in 0..=order {
        let at = simplify(&substitute_expr(&current, &sym(var), point));
        let coeff = make_div(at, num(factorial));
        if !coeff.is_zero() {
            let term = if k == 0 {
                coeff
            } else {
                simplify_mul(vec![coeff, simplify_pow(delta.clone(), num(k))])
            };
            terms.push(term);
        }
        if k < order {
            current = differentiate(&current, var)?;
            factorial = factorial.saturating_mul(k + 1);
        }
    }
    Ok(simplify_add(terms))
}

pub fn coeff(expr: &Expr, var: &str, n: i128) -> Result<Expr, String> {
    if n < 0 {
        return Ok(num(0));
    }
    let coeffs = poly_coeffs(expr, var)
        .ok_or_else(|| format!("coeff: expression is not a polynomial in {}", var))?;
    Ok(coeffs.get(n as usize).cloned().unwrap_or_else(|| num(0)))
}

pub fn degree(expr: &Expr, var: &str) -> Result<i128, String> {
    let coeffs = poly_coeffs(expr, var)
        .ok_or_else(|| format!("degree: expression is not a polynomial in {}", var))?;
    Ok(coeffs.len().saturating_sub(1) as i128)
}

// Keep imported helpers reachable when expanded in future.
#[allow(dead_code)]
fn _unused() {
    let _ = (make_add, expand);
}
