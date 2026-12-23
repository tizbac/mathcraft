//! Symbolic ordinary differential equation solving (`ode2`).
//!
//! Supported forms:
//! - first-order linear equations `y' + P(x) y = Q(x)` (including pure integration),
//! - first-order separable equations `y' = g(x) h(y)`,
//! - second-order equations `y'' = f(x)` (integrated twice),
//! - homogeneous second-order constant-coefficient equations.

use crate::ast::{Expr, call, eq, num, rat, sym};
use crate::calculus::{integrate, linear_in, solve};
use crate::simplify::{
    expand, make_div, make_neg, make_sub, simplify, simplify_add, simplify_mul, simplify_pow,
};

const DY: &str = "__mc_dy";
const D2Y: &str = "__mc_d2y";

fn dependency_order(e: &Expr, y: &str, x: &str) -> Option<u8> {
    match e {
        Expr::Sym(name) if name == y => Some(0),
        Expr::Call(name, args)
            if name == y
                && args.len() == 1
                && matches!(&args[0], Expr::Sym(var) if var == x) =>
        {
            Some(0)
        }
        _ => None,
    }
}

fn normalize_diff_call(args: &[Expr], y: &str, x: &str) -> Option<Expr> {
    if args.len() < 2 {
        return None;
    }
    let mut order = dependency_order(&args[0], y, x)?;
    for arg in &args[1..] {
        match arg {
            Expr::Sym(var) if var == x => order += 1,
            Expr::Num(n, d) if *d == 1 && *n >= 1 && *n <= 2 => order = *n as u8,
            _ => return None,
        }
    }
    match order {
        1 => Some(sym(DY)),
        2 => Some(sym(D2Y)),
        _ => None,
    }
}

fn normalize_expr(e: &Expr, y: &str, x: &str) -> Result<Expr, String> {
    match e {
        Expr::Call(name, args) if name.eq_ignore_ascii_case("diff") => {
            normalize_diff_call(args, y, x).ok_or_else(|| {
                format!("ode2: only derivatives of {y} with respect to {x} are supported")
            })
        }
        Expr::Call(name, args) if name == y && args.len() == 1 => {
            if matches!(&args[0], Expr::Sym(var) if var == x) {
                Ok(sym(y))
            } else {
                Ok(Expr::Call(name.clone(), vec![normalize_expr(&args[0], y, x)?]))
            }
        }
        Expr::Add(items) => {
            let mut out = Vec::with_capacity(items.len());
            for item in items {
                out.push(normalize_expr(item, y, x)?);
            }
            Ok(simplify_add(out))
        }
        Expr::Mul(items) => {
            let mut out = Vec::with_capacity(items.len());
            for item in items {
                out.push(normalize_expr(item, y, x)?);
            }
            Ok(simplify_mul(out))
        }
        Expr::Pow(base, exp) => Ok(simplify_pow(
            normalize_expr(base, y, x)?,
            normalize_expr(exp, y, x)?,
        )),
        Expr::Eq(a, b) => Ok(eq(
            normalize_expr(a, y, x)?,
            normalize_expr(b, y, x)?,
        )),
        Expr::List(items) => {
            let mut out = Vec::with_capacity(items.len());
            for item in items {
                out.push(normalize_expr(item, y, x)?);
            }
            Ok(Expr::List(out))
        }
        Expr::Call(name, args) => {
            let mut out = Vec::with_capacity(args.len());
            for arg in args {
                out.push(normalize_expr(arg, y, x)?);
            }
            Ok(Expr::Call(name.clone(), out))
        }
        Expr::Dot(a, b) => Ok(Expr::Dot(
            Box::new(normalize_expr(a, y, x)?),
            Box::new(normalize_expr(b, y, x)?),
        )),
        _ => Ok(e.clone()),
    }
}

fn split_separable(e: &Expr, x: &str, y: &str) -> Option<(Expr, Expr)> {
    if !e.contains_var(y) {
        return Some((e.clone(), num(1)));
    }
    if !e.contains_var(x) {
        return Some((num(1), e.clone()));
    }
    match e {
        Expr::Mul(items) => {
            let mut g = num(1);
            let mut h = num(1);
            for item in items {
                let (gi, hi) = split_separable(item, x, y)?;
                g = simplify_mul(vec![g, gi]);
                h = simplify_mul(vec![h, hi]);
            }
            Some((g, h))
        }
        Expr::Pow(base, exp) => {
            if exp.contains_var(x) || exp.contains_var(y) {
                return None;
            }
            let (gb, hb) = split_separable(base, x, y)?;
            Some((
                simplify_pow(gb, (**exp).clone()),
                simplify_pow(hb, (**exp).clone()),
            ))
        }
        _ => None,
    }
}

fn combine_exp_products(e: &Expr) -> Expr {
    match e {
        Expr::Mul(items) => {
            let mut exponents = Vec::new();
            let mut rest = Vec::new();
            for item in items {
                let item = combine_exp_products(item);
                if let Expr::Call(name, args) = &item {
                    if name.eq_ignore_ascii_case("exp") && args.len() == 1 {
                        exponents.push(args[0].clone());
                        continue;
                    }
                }
                rest.push(item);
            }
            if !exponents.is_empty() {
                let mut sum = exponents.remove(0);
                for exponent in exponents {
                    sum = simplify_add(vec![sum, exponent]);
                }
                rest.push(call("exp", vec![sum]));
            }
            simplify_mul(rest)
        }
        Expr::Add(items) => simplify_add(
            items
                .iter()
                .map(combine_exp_products)
                .collect::<Vec<_>>(),
        ),
        Expr::Pow(base, exp) => simplify_pow(
            combine_exp_products(base),
            combine_exp_products(exp),
        ),
        _ => e.clone(),
    }
}

fn solve_first_order(field: &Expr, y: &str, x: &str) -> Result<Expr, String> {
    let (coefficient, rest) = linear_in(field, DY)
        .ok_or_else(|| "ode2: first-order equation must be linear in y'".to_string())?;
    if coefficient.is_zero() {
        return Err("ode2: derivative term has zero coefficient".to_string());
    }
    let rhs = simplify(&make_div(make_neg(rest), coefficient));

    if let Some((coef, constant)) = linear_in(&rhs, y) {
        if !coef.contains_var(y) && !constant.contains_var(y) {
            let p = simplify(&make_neg(coef));
            let q = simplify(&constant);
            let integral_p = integrate(&p, x)?;
            let mu = simplify(&call("exp", vec![integral_p.clone()]));
            let integrand = combine_exp_products(&simplify_mul(vec![mu, q]));
            let integral = integrate(&integrand, x)?;
            let inner = simplify_add(vec![integral, sym("%c")]);
            let inverse_mu = simplify(&call("exp", vec![simplify(&make_neg(integral_p))]));
            let solution = simplify(&simplify_mul(vec![inner, inverse_mu]));
            return Ok(eq(sym(y), solution));
        }
    }

    let (g, h) = split_separable(&rhs, x, y).ok_or_else(|| {
        "ode2: first-order equation is neither linear nor separable".to_string()
    })?;
    if h.is_zero() {
        return Err("ode2: right-hand side has a zero coefficient".to_string());
    }
    let inverse_h = simplify_pow(h, num(-1));
    let left = simplify(&integrate(&inverse_h, y)?);
    let right = simplify(&simplify_add(vec![integrate(&g, x)?, sym("%c")]));
    Ok(eq(left, right))
}

fn exp_term(root: &Expr, x: &str) -> Expr {
    let exponent = simplify(&simplify_mul(vec![root.clone(), sym(x)]));
    simplify(&call("exp", vec![exponent]))
}

fn homogeneous_second_order(a2: &Expr, a1: &Expr, a0: &Expr, x: &str) -> Result<Expr, String> {
    let rational_coefficients = match (a2.as_rational(), a1.as_rational(), a0.as_rational()) {
        (Some(a), Some(b), Some(c)) => Some((a, b, c)),
        _ => None,
    };

    if let Some(((an, ad), (bn, bd), (cn, cd))) = rational_coefficients {
        // Normalize each rational coefficient to the same denominator for the discriminant sign.
        let common_a = ad;
        let common_b = bd;
        let common_c = cd;
        // Use Expr arithmetic so arbitrary denominators are handled by simplify.
        let a_expr = Expr::Num(an, common_a);
        let b_expr = Expr::Num(bn, common_b);
        let c_expr = Expr::Num(cn, common_c);
        let disc = simplify(&simplify_add(vec![
            simplify_pow(b_expr.clone(), num(2)),
            simplify_mul(vec![num(-4), a_expr.clone(), c_expr]),
        ]));
        if let Some((dn, dd)) = disc.as_rational() {
            let denom = Expr::Num(2 * an, ad);
            let neg_b = Expr::Num(-bn, bd);
            if dn == 0 {
                let root = simplify(&make_div(neg_b, denom));
                let exp = exp_term(&root, x);
                let poly = simplify_add(vec![sym("%k1"), simplify_mul(vec![sym("%k2"), sym(x)])]);
                return Ok(simplify(&simplify_mul(vec![poly, exp])));
            }
            if dn < 0 {
                let real = simplify(&make_div(neg_b, denom));
                let denom_sq = simplify_pow(Expr::Num(2 * an.abs(), ad), num(2));
                let imag_sq = simplify(&make_div(Expr::Num(-dn, dd), denom_sq));
                let imag = simplify_pow(imag_sq, rat(1, 2));
                let real_x = simplify(&simplify_mul(vec![real, sym(x)]));
                let imag_x = simplify(&simplify_mul(vec![imag, sym(x)]));
                let exp_real = simplify(&call("exp", vec![real_x]));
                let oscillation = simplify_add(vec![
                    simplify_mul(vec![sym("%k1"), call("sin", vec![imag_x.clone()])]),
                    simplify_mul(vec![sym("%k2"), call("cos", vec![imag_x])]),
                ]);
                return Ok(simplify(&simplify_mul(vec![exp_real, oscillation])));
            }
            let sqrt_d = simplify_pow(Expr::Num(dn, dd), rat(1, 2));
            let r1 = simplify(&make_div(
                simplify_add(vec![neg_b.clone(), sqrt_d.clone()]),
                denom.clone(),
            ));
            let r2 = simplify(&make_div(
                simplify_add(vec![neg_b, make_neg(sqrt_d)]),
                denom,
            ));
            let term1 = simplify_mul(vec![sym("%k1"), exp_term(&r1, x)]);
            let term2 = simplify_mul(vec![sym("%k2"), exp_term(&r2, x)]);
            return Ok(simplify(&simplify_add(vec![term1, term2])));
        }
    }

    let characteristic = simplify_add(vec![
        simplify_mul(vec![a2.clone(), simplify_pow(sym("__mc_r"), num(2))]),
        simplify_mul(vec![a1.clone(), sym("__mc_r")]),
        a0.clone(),
    ]);
    let solved = solve(&characteristic, "__mc_r")?;
    let roots: Vec<Expr> = match solved {
        Expr::List(items) => items
            .into_iter()
            .map(|item| match item {
                Expr::Eq(_, rhs) => simplify(&rhs),
                other => simplify(&other),
            })
            .collect(),
        other => vec![simplify(&other)],
    };
    match roots.as_slice() {
        [root] => {
            let exp = exp_term(root, x);
            let poly = simplify_add(vec![sym("%k1"), simplify_mul(vec![sym("%k2"), sym(x)])]);
            Ok(simplify(&simplify_mul(vec![poly, exp])))
        }
        [r1, r2, ..] if simplify(&make_sub(r1.clone(), r2.clone())).is_zero() => {
            let exp = exp_term(r1, x);
            let poly = simplify_add(vec![sym("%k1"), simplify_mul(vec![sym("%k2"), sym(x)])]);
            Ok(simplify(&simplify_mul(vec![poly, exp])))
        }
        [r1, r2, ..] => Ok(simplify(&simplify_add(vec![
            simplify_mul(vec![sym("%k1"), exp_term(r1, x)]),
            simplify_mul(vec![sym("%k2"), exp_term(r2, x)]),
        ]))),
        [] => Err("ode2: characteristic equation has no roots".to_string()),
    }
}

fn solve_second_order(field: &Expr, y: &str, x: &str) -> Result<Expr, String> {
    let (a2, rest) = linear_in(field, D2Y)
        .ok_or_else(|| "ode2: second-order equation must be linear in y''".to_string())?;
    if a2.is_zero()
        || a2.contains_var(x)
        || a2.contains_var(y)
        || a2.contains_var(DY)
        || a2.contains_var(D2Y)
    {
        return Err("ode2: only constant-coefficient second-order equations are supported".to_string());
    }
    let (a1, rest2) = linear_in(&rest, DY)
        .ok_or_else(|| "ode2: equation is not linear in y'".to_string())?;
    let (a0, constant) = linear_in(&rest2, y)
        .ok_or_else(|| "ode2: equation is not linear in y".to_string())?;
    if a1.contains_var(x)
        || a1.contains_var(y)
        || a0.contains_var(x)
        || a0.contains_var(y)
        || constant.contains_var(DY)
        || constant.contains_var(D2Y)
        || constant.contains_var(y)
    {
        return Err("ode2: only constant-coefficient second-order equations are supported".to_string());
    }
    let rhs = simplify(&make_neg(constant));
    if a1.is_zero() && a0.is_zero() {
        let acceleration = simplify(&make_div(rhs, a2));
        let velocity = simplify_add(vec![integrate(&acceleration, x)?, sym("%k2")]);
        let position = simplify_add(vec![integrate(&simplify(&velocity), x)?, sym("%k1")]);
        return Ok(eq(sym(y), simplify(&position)));
    }
    if !rhs.is_zero() {
        return Err(
            "ode2: non-homogeneous second-order equations with y' or y terms are not supported yet"
                .to_string(),
        );
    }
    let solution = homogeneous_second_order(&a2, &a1, &a0, x)?;
    Ok(eq(sym(y), solution))
}

/// Solve a first- or second-order ordinary differential equation for `y` as a function of `x`.
pub fn solve_ode(equation: &Expr, y: &str, x: &str) -> Result<Expr, String> {
    let normalized = match equation {
        Expr::Eq(lhs, rhs) => simplify_add(vec![
            normalize_expr(lhs, y, x)?,
            simplify_mul(vec![num(-1), normalize_expr(rhs, y, x)?]),
        ]),
        other => normalize_expr(other, y, x)?,
    };
    let field = simplify(&expand(&normalized));
    if field.contains_var(D2Y) {
        solve_second_order(&field, y, x)
    } else if field.contains_var(DY) {
        solve_first_order(&field, y, x)
    } else {
        Err(format!("ode2: equation has no derivative of {y} with respect to {x}"))
    }
}
