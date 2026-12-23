//! Differentiation, integration, equation solving and simple polynomial factoring.

use crate::ast::{Expr, call, eq, norm_rat, num, rat, sym};
use crate::simplify::{
    expand, make_div, make_neg, make_pow, make_sub, simplify, simplify_add, simplify_mul,
    simplify_pow,
};

pub fn differentiate(e: &Expr, var: &str) -> Result<Expr, String> {
    if !e.contains_var(var) {
        return Ok(num(0));
    }
    let d = diff(e, var)?;
    Ok(simplify(&d))
}

fn diff(e: &Expr, var: &str) -> Result<Expr, String> {
    if !e.contains_var(var) {
        return Ok(num(0));
    }
    match e {
        Expr::Num(_, _) | Expr::Float(_) | Expr::Sym(_) => {
            if let Expr::Sym(s) = e {
                Ok(if s == var { num(1) } else { num(0) })
            } else {
                Ok(num(0))
            }
        }
        Expr::Add(items) => {
            let terms: Result<Vec<Expr>, String> = items.iter().map(|i| diff(i, var)).collect();
            Ok(simplify_add(terms?))
        }
        Expr::Mul(items) => {
            let mut sum_terms = Vec::new();
            for (i, factor) in items.iter().enumerate() {
                if !factor.contains_var(var) {
                    continue;
                }
                let mut factors = Vec::with_capacity(items.len());
                for (j, other) in items.iter().enumerate() {
                    if i == j {
                        factors.push(diff(other, var)?);
                    } else {
                        factors.push(other.clone());
                    }
                }
                sum_terms.push(simplify_mul(factors));
            }
            if sum_terms.is_empty() {
                Ok(num(0))
            } else {
                Ok(simplify_add(sum_terms))
            }
        }
        Expr::Dot(a, b) => {
            let da = diff(a, var)?;
            let db = diff(b, var)?;
            Ok(simplify_add(vec![
                Expr::Dot(Box::new(da), b.clone()),
                Expr::Dot(Box::new((**a).clone()), Box::new(db)),
            ]))
        }
        Expr::Pow(base, exp) => {
            let du = diff(base, var)?;
            if !exp.contains_var(var) {
                // d(u^v) = v * u^(v-1) * u'
                let power = simplify_pow(
                    (**base).clone(),
                    simplify_add(vec![(**exp).clone(), num(-1)]),
                );
                Ok(simplify_mul(vec![(**exp).clone(), power, du]))
            } else if !base.contains_var(var) {
                let dv = diff(exp, var)?;
                Ok(simplify_mul(vec![
                    e.clone(),
                    call("log", vec![(**base).clone()]),
                    dv,
                ]))
            } else {
                let dv = diff(exp, var)?;
                let u = (**base).clone();
                let v = (**exp).clone();
                let term = simplify_add(vec![
                    simplify_mul(vec![dv, call("log", vec![u.clone()])]),
                    simplify_mul(vec![v, du, simplify_pow(u, num(-1))]),
                ]);
                Ok(simplify_mul(vec![e.clone(), term]))
            }
        }
        Expr::Call(name, args) => {
            if name.eq_ignore_ascii_case("atan2") && args.len() == 2 {
                let y = &args[0];
                let x = &args[1];
                let dy = diff(y, var)?;
                let dx = diff(x, var)?;
                let numerator = make_sub(
                    simplify_mul(vec![x.clone(), dy]),
                    simplify_mul(vec![y.clone(), dx]),
                );
                let denominator = simplify_add(vec![
                    simplify_pow(x.clone(), num(2)),
                    simplify_pow(y.clone(), num(2)),
                ]);
                return Ok(make_div(numerator, denominator));
            }
            if (name.eq_ignore_ascii_case("ci") || name.eq_ignore_ascii_case("si"))
                && args.len() == 1
            {
                let u = &args[0];
                let du = diff(u, var)?;
                let trig = if name.eq_ignore_ascii_case("ci") { "cos" } else { "sin" };
                return Ok(simplify_mul(vec![
                    call(trig, vec![u.clone()]),
                    make_div(du, u.clone()),
                ]));
            }
            if name.eq_ignore_ascii_case("appell_f1") && args.len() == 6 {
                let (a, b1, b2, c, x, y) = (
                    &args[0], &args[1], &args[2], &args[3], &args[4], &args[5],
                );
                if a.contains_var(var)
                    || b1.contains_var(var)
                    || b2.contains_var(var)
                    || c.contains_var(var)
                {
                    return Err(
                        "diff: cannot differentiate appell_f1 with variable parameters".to_string(),
                    );
                }
                let dx = diff(x, var)?;
                let dy = diff(y, var)?;
                let one = num(1);
                let factor = |beta: &Expr, beta_index: usize| -> Expr {
                    let f1 = call(
                        "appell_f1",
                        vec![
                            simplify_add(vec![a.clone(), one.clone()]),
                            simplify_add(vec![
                                b1.clone(),
                                if beta_index == 0 { one.clone() } else { num(0) },
                            ]),
                            simplify_add(vec![
                                b2.clone(),
                                if beta_index == 1 { one.clone() } else { num(0) },
                            ]),
                            simplify_add(vec![c.clone(), one.clone()]),
                            x.clone(),
                            y.clone(),
                        ],
                    );
                    simplify_mul(vec![a.clone(), beta.clone(), make_div(f1, c.clone())])
                };
                let term_x = simplify_mul(vec![factor(b1, 0), dx]);
                let term_y = simplify_mul(vec![factor(b2, 1), dy]);
                return Ok(simplify_add(vec![term_x, term_y]));
            }
            if args.len() != 1 {
                return Err(format!(
                    "diff: cannot differentiate {} with {} arguments",
                    name,
                    args.len()
                ));
            }
            let u = &args[0];
            let du = diff(u, var)?;
            let lname = name.to_ascii_lowercase();
            let result = match lname.as_str() {
                "sin" => simplify_mul(vec![call("cos", vec![u.clone()]), du]),
                "cos" => simplify_mul(vec![num(-1), call("sin", vec![u.clone()]), du]),
                "tan" => {
                    let c = call("cos", vec![u.clone()]);
                    let sec2 = simplify_pow(c, num(-2));
                    simplify_mul(vec![sec2, du])
                }
                "cot" => {
                    let s = call("sin", vec![u.clone()]);
                    simplify_mul(vec![num(-1), simplify_pow(s, num(-2)), du])
                }
                "sinh" => simplify_mul(vec![call("cosh", vec![u.clone()]), du]),
                "cosh" => simplify_mul(vec![call("sinh", vec![u.clone()]), du]),
                "tanh" => {
                    let c = call("cosh", vec![u.clone()]);
                    simplify_mul(vec![simplify_pow(c, num(-2)), du])
                }
                "exp" => simplify_mul(vec![call("exp", vec![u.clone()]), du]),
                "log" | "ln" => simplify_mul(vec![du, simplify_pow(u.clone(), num(-1))]),
                "sqrt" => simplify_mul(vec![du, rat(1, 2), simplify_pow(u.clone(), rat(-1, 2))]),
                "asin" | "arcsin" => {
                    let inner = simplify_add(vec![num(1), make_neg(make_pow(u.clone(), num(2)))]);
                    simplify_mul(vec![du, simplify_pow(inner, rat(-1, 2))])
                }
                "acos" | "arccos" => {
                    let inner = simplify_add(vec![num(1), make_neg(make_pow(u.clone(), num(2)))]);
                    simplify_mul(vec![num(-1), du, simplify_pow(inner, rat(-1, 2))])
                }
                "atan" | "arctan" => {
                    let inner = simplify_add(vec![num(1), make_pow(u.clone(), num(2))]);
                    simplify_mul(vec![du, simplify_pow(inner, num(-1))])
                }
                _ => {
                    return Err(format!(
                        "diff: do not know how to differentiate {}({})",
                        name, u
                    ));
                }
            };
            Ok(result)
        }
        Expr::List(items) => {
            let out: Result<Vec<Expr>, String> = items.iter().map(|i| diff(i, var)).collect();
            Ok(Expr::List(out?))
        }
        Expr::Matrix(rows) => {
            let mut out = Vec::new();
            for row in rows {
                let mut new_row = Vec::new();
                for cell in row {
                    new_row.push(diff(cell, var)?);
                }
                out.push(new_row);
            }
            Ok(Expr::Matrix(out))
        }
        Expr::Eq(a, b) => Ok(eq(diff(a, var)?, diff(b, var)?)),
        Expr::Assign(_, rhs) | Expr::FuncDef(_, _, rhs) => diff(rhs, var),
    }
}

/// Return `(a, b)` when `e` is linear in `var`, meaning `e = a*var + b`.
pub fn linear_in(e: &Expr, var: &str) -> Option<(Expr, Expr)> {
    if !e.contains_var(var) {
        return Some((num(0), e.clone()));
    }
    match e {
        Expr::Sym(s) if s == var => Some((num(1), num(0))),
        Expr::Add(items) => {
            let mut a = num(0);
            let mut b = num(0);
            for item in items {
                let (ai, bi) = linear_in(item, var)?;
                a = simplify_add(vec![a, ai]);
                b = simplify_add(vec![b, bi]);
            }
            Some((a, b))
        }
        Expr::Mul(items) => {
            let mut constant = num(1);
            let mut linear: Option<(Expr, Expr)> = None;
            for item in items {
                if item.contains_var(var) {
                    if linear.is_some() {
                        return None;
                    }
                    linear = Some(linear_in(item, var)?);
                } else {
                    constant = simplify_mul(vec![constant, item.clone()]);
                }
            }
            let (a, b) = linear?;
            Some((
                simplify_mul(vec![constant.clone(), a]),
                simplify_mul(vec![constant, b]),
            ))
        }
        Expr::Pow(base, exp) => {
            if let Expr::Sym(s) = &**base {
                if s == var {
                    if let Some(n) = exp.as_int() {
                        if n == 1 {
                            return Some((num(1), num(0)));
                        }
                    }
                }
            }
            None
        }
        _ => None,
    }
}

type Rat = (i128, i128);

fn as_rat_expr(e: &Expr) -> Option<Rat> {
    match e {
        Expr::Num(n, d) if *d != 0 => Some(norm_rat(*n, *d)),
        _ => None,
    }
}

fn rat_add(a: Rat, b: Rat) -> Option<Rat> {
    Some(norm_rat(
        a.0.checked_mul(b.1)?.checked_add(b.0.checked_mul(a.1)?)?,
        a.1.checked_mul(b.1)?,
    ))
}

fn rat_sub(a: Rat, b: Rat) -> Option<Rat> {
    rat_add(a, (-b.0, b.1))
}

fn rat_mul(a: Rat, b: Rat) -> Option<Rat> {
    Some(norm_rat(a.0.checked_mul(b.0)?, a.1.checked_mul(b.1)?))
}

fn rat_div(a: Rat, b: Rat) -> Option<Rat> {
    if b.0 == 0 {
        return None;
    }
    Some(norm_rat(a.0.checked_mul(b.1)?, a.1.checked_mul(b.0)?))
}

fn is_cosh_var(e: &Expr, var: &str) -> bool {
    matches!(
        e,
        Expr::Call(name, args)
            if name.eq_ignore_ascii_case("cosh")
                && args.len() == 1
                && matches!(&args[0], Expr::Sym(s) if s == var)
    )
}

fn cosh_term_coeff(term: &Expr, var: &str) -> Option<Rat> {
    if is_cosh_var(term, var) {
        return Some((1, 1));
    }
    let Expr::Mul(items) = term else {
        return None;
    };
    let mut coeff = (1, 1);
    let mut found = false;
    for item in items {
        if item.contains_var(var) {
            if found || !is_cosh_var(item, var) {
                return None;
            }
            found = true;
        } else {
            coeff = rat_mul(coeff, as_rat_expr(item)?)?;
        }
    }
    found.then_some(coeff)
}

/// `a + b*cosh(var)` with exact rational `a`, `b`.
fn cosh_linear(e: &Expr, var: &str) -> Option<(Rat, Rat)> {
    let mut a = (0, 1);
    let mut b = (0, 1);
    match e {
        Expr::Add(items) => {
            for item in items {
                if item.contains_var(var) {
                    b = rat_add(b, cosh_term_coeff(item, var)?)?;
                } else {
                    a = rat_add(a, as_rat_expr(item)?)?;
                }
            }
        }
        _ if e.contains_var(var) => b = cosh_term_coeff(e, var)?,
        _ => a = as_rat_expr(e)?,
    }
    Some((a, b))
}

/// Antiderivative of (a + b*cosh(x))^(-p) for positive rational a > |b| and p.
/// It uses u = tanh(x/2), which turns the integral into an Appell F1 derivative.
fn integrate_cosh_power(
    a: Rat,
    b: Rat,
    p: Rat,
    var: &str,
) -> Option<Expr> {
    if a.0 <= 0 || p.0 <= 0 || p.1 <= 0 {
        return None;
    }
    if a.0.checked_mul(b.1)? <= a.1.checked_mul(b.0.abs())? {
        return None;
    }
    if b.0 <= 0 {
        return None;
    }
    let sum = rat_add(a, b)?;
    let q = rat_div(rat_sub(a, b)?, sum)?;
    let one = (1, 1);
    let beta1 = rat_sub(one, p)?;
    let beta2 = p;
    let u = call("tanh", vec![make_div(sym(var), num(2))]);
    let u2 = simplify_pow(u.clone(), num(2));
    let q_expr = rat(q.0, q.1);
    let v = simplify_mul(vec![q_expr, u2.clone()]);
    let f1 = call(
        "appell_f1",
        vec![
            rat(1, 2),
            rat(beta1.0, beta1.1),
            rat(beta2.0, beta2.1),
            rat(3, 2),
            u2,
            v,
        ],
    );
    let scale = simplify_mul(vec![
        num(2),
        simplify_pow(rat(sum.0, sum.1), rat(-p.0, p.1)),
    ]);
    Some(simplify_mul(vec![scale, u, f1]))
}

fn is_e_constant(e: &Expr) -> bool {
    matches!(e, Expr::Sym(s) if s == "e" || s == "%e")
}

/// The argument of `exp(arg)` or `e^arg` when `arg` is linear in `var`,
/// returning the exponential expression and the linear coefficient.
fn exp_linear_arg(e: &Expr, var: &str) -> Option<(Expr, Expr)> {
    let exponent = match e {
        Expr::Call(name, args)
            if name.eq_ignore_ascii_case("exp") && args.len() == 1 =>
        {
            &args[0]
        }
        Expr::Pow(base, exponent) if is_e_constant(base) => exponent,
        _ => return None,
    };
    let (a, _b) = linear_in(exponent, var)?;
    if a.is_zero() {
        return None;
    }
    Some((e.clone(), a))
}

pub fn integrate(e: &Expr, var: &str) -> Result<Expr, String> {
    if !e.contains_var(var) {
        return Ok(simplify_mul(vec![e.clone(), sym(var)]));
    }
    let result = integrate_raw(e, var)?;
    Ok(simplify(&result))
}

fn integrate_raw(e: &Expr, var: &str) -> Result<Expr, String> {
    if !e.contains_var(var) {
        return Ok(simplify_mul(vec![e.clone(), sym(var)]));
    }
    match e {
        Expr::Sym(s) if s == var => Ok(make_div(simplify_pow(sym(var), num(2)), num(2))),
        Expr::Add(items) => {
            let mut terms = Vec::new();
            for item in items {
                terms.push(integrate_raw(item, var)?);
            }
            Ok(simplify_add(terms))
        }
        Expr::Mul(items) => {
            let mut constant = Vec::new();
            let mut dependent = Vec::new();
            for item in items {
                if item.contains_var(var) {
                    dependent.push(item.clone());
                } else {
                    constant.push(item.clone());
                }
            }
            if dependent.is_empty() {
                return Ok(simplify_mul(vec![e.clone(), sym(var)]));
            }
            if dependent.len() == 1 {
                let inner = integrate_raw(&dependent[0], var)?;
                constant.push(inner);
                return Ok(simplify_mul(constant));
            }
            // Integration by parts for a polynomial times sin/cos/exp of a linear argument.
            for (index, item) in items.iter().enumerate() {
                if !item.contains_var(var) {
                    continue;
                }
                let is_elementary = match item {
                    Expr::Call(name, args) if args.len() == 1 => {
                        matches!(
                            name.to_ascii_lowercase().as_str(),
                            "sin" | "cos" | "exp" | "sinh" | "cosh"
                        ) && linear_in(&args[0], var).is_some_and(|(a, _)| !a.is_zero())
                    }
                    _ => false,
                };
                if !is_elementary {
                    continue;
                }
                let rest_factors: Vec<Expr> = items
                    .iter()
                    .enumerate()
                    .filter(|(j, _)| *j != index)
                    .map(|(_, x)| x.clone())
                    .collect();
                let u = simplify_mul(rest_factors);
                if poly_coeffs(&u, var).is_none() {
                    continue;
                }
                let v = integrate_raw(item, var)?;
                let du = differentiate(&u, var)?;
                let tail_integrand = simplify_mul(vec![v.clone(), du]);
                let tail = integrate_raw(&tail_integrand, var)?;
                return Ok(make_sub(simplify_mul(vec![u, v]), tail));
            }
            Err(format!(
                "integrate: cannot integrate product {} yet",
                crate::format::plain(e)
            ))
        }
        Expr::Pow(base, exp) => {
            if exp.contains_var(var) {
                return Err(format!("integrate: exponent contains {}", var));
            }
            let exp = (**exp).clone();
            if let Some((a, _b)) = linear_in(base, var) {
                if !a.is_zero() {
                    if exp.as_rational() == Some((-1, 1)) {
                        let log = call("log", vec![(**base).clone()]);
                        return Ok(make_div(log, a));
                    }
                    let next_exp = simplify_add(vec![exp.clone(), num(1)]);
                    let power = simplify_pow((**base).clone(), next_exp.clone());
                    let denom = simplify_mul(vec![a, next_exp]);
                    return Ok(make_div(power, denom));
                }
            }
            if let Expr::Sym(s) = &**base {
                if s == var && exp.as_rational() != Some((-1, 1)) {
                    let next_exp = simplify_add(vec![exp.clone(), num(1)]);
                    let power = simplify_pow(sym(var), next_exp.clone());
                    return Ok(make_div(power, next_exp));
                }
            }
            if let Some((en, ed)) = exp.as_rational() {
                if en < 0 {
                    if let Some((a, b)) = cosh_linear(base, var) {
                        let p = norm_rat(-en, ed);
                        if let Some(result) =
                            integrate_cosh_power(a, b, p, var)
                        {
                            return Ok(result);
                        }
                    }
                }
            }
            Err(format!(
                "integrate: cannot integrate {} with respect to {}",
                crate::format::plain(e),
                var
            ))
        }
        Expr::Call(name, args) if args.len() == 1 => {
            let u = &args[0];
            let lname = name.to_ascii_lowercase();
            if lname == "sin" || lname == "cos" {
                if let Some((_, coefficient)) = exp_linear_arg(u, var) {
                    let special = if lname == "cos" { "Ci" } else { "Si" };
                    return Ok(make_div(call(special, vec![u.clone()]), coefficient));
                }
            }
            let (a, _b) = match linear_in(u, var) {
                Some(pair) if !pair.0.is_zero() => pair,
                _ => {
                    return Err(format!(
                        "integrate: cannot integrate {} with respect to {}",
                        crate::format::plain(e),
                        var
                    ));
                }
            };
            let lname = name.to_ascii_lowercase();
            let result = match lname.as_str() {
                "sin" => make_neg(make_div(call("cos", vec![u.clone()]), a)),
                "cos" => make_div(call("sin", vec![u.clone()]), a),
                "tan" => make_neg(make_div(call("log", vec![call("cos", vec![u.clone()])]), a)),
                "exp" => make_div(call("exp", vec![u.clone()]), a),
                "sinh" => make_div(call("cosh", vec![u.clone()]), a),
                "cosh" => make_div(call("sinh", vec![u.clone()]), a),
                "log" | "ln" => {
                    let term = make_sub(
                        simplify_mul(vec![u.clone(), call("log", vec![u.clone()])]),
                        u.clone(),
                    );
                    make_div(term, a)
                }
                _ => {
                    return Err(format!(
                        "integrate: cannot integrate {}({}) with respect to {}",
                        name, u, var
                    ));
                }
            };
            Ok(result)
        }
        _ => Err(format!(
            "integrate: cannot integrate {} with respect to {}",
            crate::format::plain(e),
            var
        )),
    }
}

// ---------------------------------------------------------------------------
// Equation solving

fn poly_trim(mut p: Vec<Expr>) -> Vec<Expr> {
    while p.len() > 1 && p.last().is_some_and(|c| c.is_zero()) {
        p.pop();
    }
    if p.is_empty() {
        p.push(num(0));
    }
    p
}

fn poly_add(a: &[Expr], b: &[Expr]) -> Vec<Expr> {
    let n = a.len().max(b.len());
    let mut out = Vec::with_capacity(n);
    for i in 0..n {
        let ai = a.get(i).cloned().unwrap_or_else(|| num(0));
        let bi = b.get(i).cloned().unwrap_or_else(|| num(0));
        out.push(simplify_add(vec![ai, bi]));
    }
    poly_trim(out)
}

fn poly_mul(a: &[Expr], b: &[Expr]) -> Vec<Expr> {
    let mut out = vec![num(0); a.len() + b.len() - 1];
    for (i, ai) in a.iter().enumerate() {
        for (j, bj) in b.iter().enumerate() {
            let prod = simplify_mul(vec![ai.clone(), bj.clone()]);
            out[i + j] = simplify_add(vec![out[i + j].clone(), prod]);
        }
    }
    poly_trim(out)
}

pub fn poly_coeffs(e: &Expr, var: &str) -> Option<Vec<Expr>> {
    let expanded = expand(e);
    poly_coeffs_expanded(&expanded, var)
}

fn poly_coeffs_expanded(e: &Expr, var: &str) -> Option<Vec<Expr>> {
    if !e.contains_var(var) {
        return Some(vec![e.clone()]);
    }
    match e {
        Expr::Sym(s) if s == var => Some(vec![num(0), num(1)]),
        Expr::Add(items) => {
            let mut acc = vec![num(0)];
            for item in items {
                let c = poly_coeffs_expanded(item, var)?;
                acc = poly_add(&acc, &c);
            }
            Some(poly_trim(acc))
        }
        Expr::Mul(items) => {
            let mut acc = vec![num(1)];
            for item in items {
                let c = poly_coeffs_expanded(item, var)?;
                acc = poly_mul(&acc, &c);
            }
            Some(poly_trim(acc))
        }
        Expr::Pow(base, exp) => {
            let n = exp.as_int()?;
            if n < 0 || n > 64 {
                return None;
            }
            let c = poly_coeffs_expanded(base, var)?;
            let mut acc = vec![num(1)];
            for _ in 0..n {
                acc = poly_mul(&acc, &c);
            }
            Some(poly_trim(acc))
        }
        _ => None,
    }
}

pub fn solve(e: &Expr, var: &str) -> Result<Expr, String> {
    let equation = match e {
        Expr::Eq(lhs, rhs) => simplify_add(vec![
            (**lhs).clone(),
            simplify_mul(vec![num(-1), (**rhs).clone()]),
        ]),
        other => other.clone(),
    };
    let coeffs = poly_coeffs(&equation, var)
        .ok_or_else(|| format!("solve: expression is not a polynomial in {}", var))?;
    let coeffs = poly_trim(coeffs);
    let roots = solve_coeffs(coeffs)?;
    let solutions = roots
        .into_iter()
        .map(|r| eq(sym(var), simplify(&r)))
        .collect();
    Ok(Expr::List(solutions))
}

fn equation_field(e: &Expr) -> Expr {
    match e {
        Expr::Eq(lhs, rhs) => simplify_add(vec![
            (**lhs).clone(),
            simplify_mul(vec![num(-1), (**rhs).clone()]),
        ]),
        other => simplify(other),
    }
}

fn contains_any_var(e: &Expr, vars: &[String]) -> bool {
    vars.iter().any(|var| e.contains_var(var))
}

/// Solve a system of equations for several variables.
///
/// Equations may be linear or nonlinear. A variable is eliminated whenever an equation is linear in
/// it with a coefficient free of all unknowns; the remaining univariate equation is solved with
/// [`solve`]. Returns a list of solution lists (each a list of equations).
pub fn solve_system(equations: &[Expr], vars: &[String]) -> Result<Expr, String> {
    if vars.is_empty() {
        return Err("solve: variable list is empty".to_string());
    }
    let mut unique = Vec::new();
    for var in vars {
        if !unique.iter().any(|v| v == var) {
            unique.push(var.clone());
        }
    }
    let fields: Vec<Expr> = equations
        .iter()
        .map(equation_field)
        .collect();
    let solutions = solve_system_rec(&fields, &unique)?;
    let mut result = Vec::new();
    for solution in solutions {
        let mut list = Vec::new();
        for var in vars {
            if let Some((_, value)) = solution.iter().find(|(name, _)| name == var) {
                list.push(eq(sym(var), value.clone()));
            }
        }
        result.push(Expr::List(list));
    }
    Ok(Expr::List(result))
}

fn solve_system_rec(
    equations: &[Expr],
    vars: &[String],
) -> Result<Vec<Vec<(String, Expr)>>, String> {
    let mut fields = Vec::new();
    for equation in equations {
        let field = simplify(equation);
        if !contains_any_var(&field, vars) {
            if !field.is_zero() {
                return Ok(Vec::new());
            }
            continue;
        }
        fields.push(field);
    }
    if vars.is_empty() {
        return Ok(vec![Vec::new()]);
    }
    if fields.is_empty() {
        return Err("solve: fewer equations than variables".to_string());
    }

    for (eq_index, field) in fields.iter().enumerate() {
        for (var_index, var) in vars.iter().enumerate() {
            if let Some((coefficient, rest)) = linear_in(field, var) {
                if !coefficient.is_zero() && !contains_any_var(&coefficient, vars) {
                    let value = simplify(&make_div(make_neg(rest), coefficient));
                    let var_expr = sym(var);
                    let mut remaining = Vec::new();
                    for (index, other) in fields.iter().enumerate() {
                        if index == eq_index {
                            continue;
                        }
                        remaining.push(simplify(&substitute_expr(other, &var_expr, &value)));
                    }
                    let mut rest_vars = vars.to_vec();
                    rest_vars.remove(var_index);
                    let sub_solutions = solve_system_rec(&remaining, &rest_vars)?;
                    let mut out = Vec::new();
                    for solution in sub_solutions {
                        let mut value = value.clone();
                        for (name, replacement) in &solution {
                            value = simplify(&substitute_expr(&value, &sym(name), replacement));
                        }
                        let mut solution = solution;
                        solution.push((var.clone(), simplify(&value)));
                        out.push(solution);
                    }
                    return Ok(out);
                }
            }
        }
    }

    if vars.len() == 1 {
        let var = &vars[0];
        let equation = &fields[0];
        let solved = solve(equation, var)?;
        let roots: Vec<Expr> = match solved {
            Expr::List(items) => items
                .into_iter()
                .map(|item| match item {
                    Expr::Eq(_, rhs) => *rhs,
                    other => other,
                })
                .collect(),
            other => vec![other],
        };
        let mut out = Vec::new();
        for root in roots {
            let mut valid = true;
            for field in &fields {
                let check = simplify(&expand(&substitute_expr(field, &sym(var), &root)));
                if !check.is_zero() {
                    valid = false;
                    break;
                }
            }
            if valid {
                out.push(vec![(
                    var.clone(),
                    simplify(&crate::algebra::ratsimp(&root)),
                )]);
            }
        }
        return Ok(out);
    }

    if vars.len() == 2 {
        return crate::polysys::solve_two_variable_system(&fields, &vars[0], &vars[1]);
    }

    Err(
        "solve: system needs a linear equation with coefficients free of the unknowns to eliminate a variable"
            .to_string(),
    )
}

fn solve_coeffs(mut coeffs: Vec<Expr>) -> Result<Vec<Expr>, String> {
    let mut roots: Vec<Expr> = Vec::new();
    // Peel rational roots until at most a quadratic remains.
    while coeffs.len() > 3 {
        let Some(root) = rational_root_of(&coeffs) else {
            return Err(format!(
                "solve: cannot solve polynomial of degree {} (no rational factor found)",
                coeffs.len() - 1
            ));
        };
        let rats = rational_poly(&coeffs)
            .ok_or_else(|| "solve: rational coefficient expected".to_string())?;
        let quotient = synthetic_div(&rats, root)
            .ok_or_else(|| "solve: rational root division failed".to_string())?;
        let root_expr = simplify(&rat_to_expr(root));
        if !roots.iter().any(|r| r == &root_expr) {
            roots.push(root_expr);
        }
        coeffs = poly_trim(quotient.into_iter().map(rat_to_expr).collect());
    }
    let degree = coeffs.len().saturating_sub(1);
    match degree {
        0 => {
            if !coeffs[0].is_zero() {
                return Ok(vec![]);
            }
            return Ok(vec![]);
        }
        1 => {
            let root = make_div(make_neg(coeffs[0].clone()), coeffs[1].clone());
            let root = simplify(&root);
            if !roots.iter().any(|r| r == &root) {
                roots.push(root);
            }
        }
        2 => {
            let a = coeffs[2].clone();
            let b = coeffs[1].clone();
            let c = coeffs[0].clone();
            let disc = simplify_add(vec![
                simplify_pow(b.clone(), num(2)),
                simplify_mul(vec![num(-1), num(4), a.clone(), c]),
            ]);
            let sqrt_d = simplify_pow(disc, rat(1, 2));
            let neg_b = make_neg(b);
            let denom = simplify_mul(vec![num(2), a]);
            let r1 = simplify(&make_div(
                simplify_add(vec![neg_b.clone(), sqrt_d.clone()]),
                denom.clone(),
            ));
            let r2 = simplify(&make_div(
                simplify_add(vec![neg_b, make_neg(sqrt_d)]),
                denom,
            ));
            for r in [r1, r2] {
                if !roots.iter().any(|existing| existing == &r) {
                    roots.push(r);
                }
            }
        }
        _ => unreachable!(),
    }
    roots.sort_by(|a, b| match (a.as_float(), b.as_float()) {
        (Some(x), Some(y)) => x
            .partial_cmp(&y)
            .unwrap_or(std::cmp::Ordering::Equal)
            .then_with(|| crate::format::plain(a).cmp(&crate::format::plain(b))),
        (Some(_), None) => std::cmp::Ordering::Less,
        (None, Some(_)) => std::cmp::Ordering::Greater,
        _ => crate::format::plain(a).cmp(&crate::format::plain(b)),
    });
    Ok(roots)
}

fn rational_root_of(coeffs: &[Expr]) -> Option<(i128, i128)> {
    let rats = rational_poly(coeffs)?;
    if rats.len() < 2 {
        return None;
    }
    let mut lcm = 1i128;
    for (_, d) in &rats {
        let g = crate::ast::gcd(lcm, *d);
        let f = d / g;
        lcm = lcm.checked_mul(f)?;
    }
    let mut ints = Vec::new();
    for (n, d) in &rats {
        ints.push(n.checked_mul(lcm / d)?);
    }
    let mut content = 0i128;
    for v in &ints {
        content = crate::ast::gcd(content, *v);
    }
    if content > 1 {
        for v in &mut ints {
            *v /= content;
        }
    }
    if ints.last().is_some_and(|v| *v < 0) {
        for v in &mut ints {
            *v = -*v;
        }
    }
    let leading = *ints.last().unwrap_or(&1);
    let constant = ints[0];
    let p_divs = divisors(constant);
    let q_divs = divisors(leading);
    for p in p_divs {
        for q in &q_divs {
            if *q == 0 {
                continue;
            }
            for sign in [1i128, -1i128] {
                if p == 0 && sign < 0 {
                    continue;
                }
                let cand = crate::ast::norm_rat(sign * p, *q);
                if poly_eval_rat(&rats, cand).is_some_and(|v| v.0 == 0) {
                    return Some(cand);
                }
            }
        }
    }
    None
}

// ---------------------------------------------------------------------------
// Basic polynomial factoring over the rationals

fn divisors(n: i128) -> Vec<i128> {
    let n = n.abs();
    if n == 0 {
        return vec![0];
    }
    let mut out = Vec::new();
    let mut i = 1i128;
    while i * i <= n && i <= 1_000_000 {
        if n % i == 0 {
            out.push(i);
            if i != n / i {
                out.push(n / i);
            }
        }
        i += 1;
    }
    out.sort_unstable();
    out.dedup();
    out
}

fn rational_poly(coeffs: &[Expr]) -> Option<Vec<(i128, i128)>> {
    let mut out = Vec::new();
    for c in coeffs {
        match c.as_rational() {
            Some((n, d)) => out.push((n, d)),
            None => return None,
        }
    }
    Some(out)
}

fn r_add(a: (i128, i128), b: (i128, i128)) -> Option<(i128, i128)> {
    let n = a.0.checked_mul(b.1)?.checked_add(b.0.checked_mul(a.1)?)?;
    let d = a.1.checked_mul(b.1)?;
    if d == 0 {
        None
    } else {
        Some(crate::ast::norm_rat(n, d))
    }
}

fn r_mul(a: (i128, i128), b: (i128, i128)) -> Option<(i128, i128)> {
    let n = a.0.checked_mul(b.0)?;
    let d = a.1.checked_mul(b.1)?;
    if d == 0 {
        None
    } else {
        Some(crate::ast::norm_rat(n, d))
    }
}

fn poly_eval_rat(coeffs: &[(i128, i128)], x: (i128, i128)) -> Option<(i128, i128)> {
    let mut acc = (0i128, 1i128);
    for c in coeffs.iter().rev() {
        acc = r_add(r_mul(acc, x)?, *c)?;
    }
    Some(acc)
}

fn synthetic_div(coeffs: &[(i128, i128)], root: (i128, i128)) -> Option<Vec<(i128, i128)>> {
    // Coeffs are ascending; divide by (x - root).
    let n = coeffs.len();
    if n < 2 {
        return None;
    }
    let mut quotient = vec![(0i128, 1i128); n - 1];
    let leading = coeffs[n - 1];
    quotient[n - 2] = leading;
    for i in (1..n - 1).rev() {
        let product = r_mul(root, quotient[i])?;
        quotient[i - 1] = r_add(coeffs[i], product)?;
    }
    let rem = r_add(coeffs[0], r_mul(root, quotient[0])?)?;
    if rem.0 != 0 {
        return None;
    }
    Some(quotient)
}

fn rat_to_expr(r: (i128, i128)) -> Expr {
    let (n, d) = crate::ast::norm_rat(r.0, r.1);
    rat(n, d)
}

fn poly_to_expr(coeffs: &[(i128, i128)], var: &str) -> Expr {
    let mut terms = Vec::new();
    for (i, c) in coeffs.iter().enumerate() {
        if c.0 == 0 {
            continue;
        }
        let coeff = rat_to_expr(*c);
        if i == 0 {
            terms.push(coeff);
        } else if i == 1 {
            terms.push(simplify_mul(vec![coeff, sym(var)]));
        } else {
            terms.push(simplify_mul(vec![
                coeff,
                simplify_pow(sym(var), num(i as i128)),
            ]));
        }
    }
    if terms.is_empty() {
        num(0)
    } else {
        simplify_add(terms)
    }
}

fn integer_sqrt(n: u128) -> Option<u128> {
    if n == 0 {
        return Some(0);
    }
    let mut x = (n as f64).sqrt() as u128;
    while x > 0 && x.saturating_mul(x) > n {
        x -= 1;
    }
    while (x + 1).saturating_mul(x + 1) <= n {
        x += 1;
    }
    if x.saturating_mul(x) == n { Some(x) } else { None }
}

fn square_root_expr(e: &Expr) -> Option<Expr> {
    match e {
        Expr::Num(n, d) if *n >= 0 && *d > 0 => {
            let sn = integer_sqrt(*n as u128)?;
            let sd = integer_sqrt(*d as u128)?;
            Some(Expr::Num(sn as i128, sd as i128))
        }
        Expr::Pow(base, exponent) => {
            let n = exponent.as_int()?;
            if n % 2 != 0 || n < 0 {
                return None;
            }
            Some(simplify_pow((**base).clone(), num(n / 2)))
        }
        Expr::Mul(items) => {
            let mut out = Vec::with_capacity(items.len());
            for item in items {
                out.push(square_root_expr(item)?);
            }
            Some(simplify_mul(out))
        }
        _ => None,
    }
}

fn factor_multivariate(e: &Expr) -> Option<Expr> {
    let terms: Vec<&Expr> = match e {
        Expr::Add(items) if items.len() == 2 => items.iter().collect(),
        _ => return None,
    };
    let (neg0, pos0) = crate::ast::split_sign(terms[0]);
    let (neg1, pos1) = crate::ast::split_sign(terms[1]);
    if neg0 == neg1 {
        return None;
    }
    let (positive, negative) = if neg0 { (&pos1, &pos0) } else { (&pos0, &pos1) };
    let a = square_root_expr(positive)?;
    let b = square_root_expr(negative)?;
    let left = simplify_add(vec![a.clone(), simplify_mul(vec![num(-1), b.clone()])]);
    let right = simplify_add(vec![a, b]);
    Some(simplify_mul(vec![left, right]))
}

pub fn factor(e: &Expr) -> Result<Expr, String> {
    let expanded = expand(e);
    let mut symbols: Vec<String> = Vec::new();
    collect_symbols(&expanded, &mut symbols);
    if symbols.len() != 1 {
        if let Some(factored) = factor_multivariate(&expanded) {
            return Ok(factored);
        }
        return Ok(expanded);
    }
    let var = &symbols[0];
    let coeffs = match poly_coeffs_expanded(&expanded, var) {
        Some(c) => c,
        None => return Ok(expanded),
    };
    let rats = match rational_poly(&coeffs) {
        Some(r) => r,
        None => return Ok(expanded),
    };
    if rats.len() <= 1 {
        return Ok(expanded);
    }
    // Scale to a primitive integer polynomial for root candidate search.
    let mut lcm = 1i128;
    for (_, d) in &rats {
        let g = crate::ast::gcd(lcm, *d);
        let f = d / g;
        lcm = match lcm.checked_mul(f) {
            Some(v) => v,
            None => return Ok(expanded),
        };
    }
    let mut ints: Vec<i128> = Vec::new();
    for (n, d) in &rats {
        let scale = lcm / d;
        match n.checked_mul(scale) {
            Some(v) => ints.push(v),
            None => return Ok(expanded),
        }
    }
    let mut content = 0i128;
    for v in &ints {
        content = crate::ast::gcd(content, *v);
    }
    if content > 1 {
        for v in &mut ints {
            *v /= content;
        }
    }
    if ints.last().is_some_and(|v| *v < 0) {
        for v in &mut ints {
            *v = -*v;
        }
    }
    let leading = *ints.last().unwrap_or(&1);
    let constant = ints[0];
    let p_divs = divisors(constant);
    let q_divs = divisors(leading);
    let mut factors: Vec<Expr> = Vec::new();
    let mut found_any = false;
    let mut remaining = rats.clone();
    let degree = remaining.len() - 1;
    if degree <= 8 {
        for _ in 0..degree {
            if remaining.len() <= 1 {
                break;
            }
            let mut root_found = None;
            'search: for p in &p_divs {
                for q in &q_divs {
                    if *q == 0 {
                        continue;
                    }
                    for sign in [1i128, -1i128] {
                        let cand = crate::ast::norm_rat(sign * p, *q);
                        if poly_eval_rat(&remaining, cand).is_some_and(|v| v.0 == 0) {
                            root_found = Some(cand);
                            break 'search;
                        }
                        if *p == 0 {
                            break;
                        }
                    }
                }
            }
            let Some(root) = root_found else {
                break;
            };
            if let Some(quotient) = synthetic_div(&remaining, root) {
                // Factor (x - root)
                let lin = simplify_add(vec![
                    sym(var),
                    simplify_mul(vec![num(-1), rat_to_expr(root)]),
                ]);
                factors.push(lin);
                found_any = true;
                remaining = quotient;
            } else {
                break;
            }
        }
    }
    if !found_any {
        return Ok(expanded);
    }
    let rem_expr = poly_to_expr(&remaining, var);
    let mut product = factors;
    if !(matches!(rem_expr, Expr::Num(n, d) if n == d && n != 0)) && !rem_expr.is_one() {
        product.push(rem_expr);
    }
    Ok(simplify_mul(product))
}

fn collect_symbols(e: &Expr, out: &mut Vec<String>) {
    match e {
        Expr::Sym(s) => {
            if !matches!(
                s.as_str(),
                "%pi" | "pi" | "%e" | "%i" | "e" | "inf" | "minf" | "und"
            ) && !out.contains(s)
            {
                out.push(s.clone());
            }
        }
        Expr::Add(items) | Expr::Mul(items) | Expr::List(items) => {
            for item in items {
                collect_symbols(item, out);
            }
        }
        Expr::Pow(a, b) | Expr::Eq(a, b) | Expr::Dot(a, b) => {
            collect_symbols(a, out);
            collect_symbols(b, out);
        }
        Expr::Call(_, args) => {
            for arg in args {
                collect_symbols(arg, out);
            }
        }
        Expr::Matrix(rows) => {
            for row in rows {
                for cell in row {
                    collect_symbols(cell, out);
                }
            }
        }
        Expr::Assign(_, rhs) | Expr::FuncDef(_, _, rhs) => collect_symbols(rhs, out),
        Expr::Num(_, _) | Expr::Float(_) => {}
    }
}

pub fn substitute_expr(e: &Expr, target: &Expr, replacement: &Expr) -> Expr {
    if e == target {
        return replacement.clone();
    }
    match e {
        Expr::Sym(s) => {
            if let Expr::Sym(t) = target {
                if s == t {
                    return replacement.clone();
                }
            }
            e.clone()
        }
        Expr::Add(items) => Expr::Add(
            items
                .iter()
                .map(|i| substitute_expr(i, target, replacement))
                .collect(),
        ),
        Expr::Mul(items) => Expr::Mul(
            items
                .iter()
                .map(|i| substitute_expr(i, target, replacement))
                .collect(),
        ),
        Expr::Pow(a, b) => Expr::Pow(
            Box::new(substitute_expr(a, target, replacement)),
            Box::new(substitute_expr(b, target, replacement)),
        ),
        Expr::Dot(a, b) => Expr::Dot(
            Box::new(substitute_expr(a, target, replacement)),
            Box::new(substitute_expr(b, target, replacement)),
        ),
        Expr::Call(name, args) => Expr::Call(
            name.clone(),
            args.iter()
                .map(|a| substitute_expr(a, target, replacement))
                .collect(),
        ),
        Expr::List(items) => Expr::List(
            items
                .iter()
                .map(|i| substitute_expr(i, target, replacement))
                .collect(),
        ),
        Expr::Matrix(rows) => Expr::Matrix(
            rows.iter()
                .map(|r| {
                    r.iter()
                        .map(|c| substitute_expr(c, target, replacement))
                        .collect()
                })
                .collect(),
        ),
        Expr::Eq(a, b) => eq(
            substitute_expr(a, target, replacement),
            substitute_expr(b, target, replacement),
        ),
        Expr::Assign(name, rhs) => Expr::Assign(
            name.clone(),
            Box::new(substitute_expr(rhs, target, replacement)),
        ),
        Expr::FuncDef(name, params, rhs) => Expr::FuncDef(
            name.clone(),
            params.clone(),
            Box::new(substitute_expr(rhs, target, replacement)),
        ),
        Expr::Num(_, _) | Expr::Float(_) => e.clone(),
    }
}
