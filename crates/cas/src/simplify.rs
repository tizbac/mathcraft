//! Exact and symbolic simplification.

use crate::ast::{Expr, add, call, eq, flo, mul, num, pow, rat, split_sign, sym};
use std::cmp::Ordering;

fn rat_add(a: (i128, i128), b: (i128, i128)) -> Option<(i128, i128)> {
    let n = a.0.checked_mul(b.1)?.checked_add(b.0.checked_mul(a.1)?)?;
    let d = a.1.checked_mul(b.1)?;
    if d == 0 {
        None
    } else {
        Some(crate::ast::norm_rat(n, d))
    }
}

fn rat_mul(a: (i128, i128), b: (i128, i128)) -> Option<(i128, i128)> {
    let n = a.0.checked_mul(b.0)?;
    let d = a.1.checked_mul(b.1)?;
    if d == 0 {
        None
    } else {
        Some(crate::ast::norm_rat(n, d))
    }
}

fn rat_pow(a: (i128, i128), exp: i128) -> Option<(i128, i128)> {
    if exp == 0 {
        return Some((1, 1));
    }
    let e = if exp < 0 { exp.checked_neg()? } else { exp };
    if e > u32::MAX as i128 {
        return None;
    }
    let n = a.0.checked_pow(e as u32)?;
    let d = a.1.checked_pow(e as u32)?;
    let (n, d) = if exp < 0 {
        if n == 0 {
            return None;
        }
        (d, n)
    } else {
        (n, d)
    };
    Some(crate::ast::norm_rat(n, d))
}

fn isqrt_u128(n: u128) -> u128 {
    if n < 2 {
        return n;
    }
    let mut lo = 0u128;
    let mut hi = (1u128 << 64).min(n);
    while lo < hi {
        let mid = (lo + hi + 1) / 2;
        if mid <= n / mid {
            lo = mid;
        } else {
            hi = mid - 1;
        }
    }
    lo
}

fn sqrt_rational(n: i128, d: i128) -> Option<(i128, i128)> {
    if n < 0 || d <= 0 {
        return None;
    }
    let rn = isqrt_u128(n as u128);
    let rd = isqrt_u128(d as u128);
    if rn * rn == n as u128 && rd * rd == d as u128 {
        Some(crate::ast::norm_rat(rn as i128, rd as i128))
    } else {
        None
    }
}

/// Pull square factors out of `n`: returns `(outside, square_free_inside)`.
fn extract_square(n: u128) -> (u128, u128) {
    if n < 4 {
        return (1, n);
    }
    let mut outside = 1u128;
    let mut rest = n;
    let mut p = 2u128;
    while p * p <= rest && p <= 100_000 {
        while rest % (p * p) == 0 {
            rest /= p * p;
            outside *= p;
        }
        p += 1;
    }
    (outside, rest)
}

fn int_expr((n, d): (i128, i128)) -> Expr {
    Expr::Num(n, d)
}

fn appell_f1_float(a: f64, b1: f64, b2: f64, c: f64, x: f64, y: f64) -> Option<f64> {
    if !a.is_finite()
        || !b1.is_finite()
        || !b2.is_finite()
        || !c.is_finite()
        || !x.is_finite()
        || !y.is_finite()
    {
        return None;
    }
    if (a - 0.5).abs() < 1e-12 && (c - 1.5).abs() < 1e-12 {
        if x >= 1.0 || y >= 1.0 {
            return None;
        }
        // Euler integral after t = s^2: F1(1/2; b1, b2; 3/2; x, y)
        // = integral_0^1 (1 - x*s^2)^(-b1) (1 - y*s^2)^(-b2) ds.
        let f = |s: f64| -> f64 {
            let u = 1.0 - x * s * s;
            let v = 1.0 - y * s * s;
            if u <= 0.0 || v <= 0.0 {
                return f64::NAN;
            }
            u.powf(-b1) * v.powf(-b2)
        };
        let value = adaptive_simpson(&f, 0.0, 1.0, 1e-11, 18);
        return value.is_finite().then_some(value);
    }
    if x.abs() >= 0.95 || y.abs() >= 0.95 {
        return None;
    }
    let mut total = 0.0f64;
    let mut term_m = 1.0f64;
    for m in 0..200 {
        let mut term_n = term_m;
        let mut inner = 0.0f64;
        for n in 0..200 {
            inner += term_n;
            if term_n.abs() <= 1e-15 * inner.abs().max(1e-300) {
                break;
            }
            let nf = n as f64;
            term_n *= (a + m as f64 + nf) * (b2 + nf)
                / ((c + m as f64 + nf) * (nf + 1.0))
                * y;
        }
        total += inner;
        if term_m.abs() <= 1e-15 * total.abs().max(1e-300) {
            break;
        }
        let mf = m as f64;
        term_m *= (a + mf) * (b1 + mf) / ((c + mf) * (mf + 1.0)) * x;
    }
    total.is_finite().then_some(total)
}

fn adaptive_simpson<F: Fn(f64) -> f64>(
    f: &F,
    a: f64,
    b: f64,
    eps: f64,
    depth: u32,
) -> f64 {
    let m = (a + b) * 0.5;
    let (fa, fm, fb) = (f(a), f(m), f(b));
    if !fa.is_finite() || !fm.is_finite() || !fb.is_finite() {
        return f64::NAN;
    }
    let whole = (b - a) / 6.0 * (fa + 4.0 * fm + fb);
    fn refine<F: Fn(f64) -> f64>(
        f: &F,
        a: f64,
        b: f64,
        fa: f64,
        fm: f64,
        fb: f64,
        whole: f64,
        eps: f64,
        depth: u32,
    ) -> f64 {
        let m = (a + b) * 0.5;
        let lm = (a + m) * 0.5;
        let rm = (m + b) * 0.5;
        let (flm, frm) = (f(lm), f(rm));
        if !flm.is_finite() || !frm.is_finite() {
            return f64::NAN;
        }
        let left = (m - a) / 6.0 * (fa + 4.0 * flm + fm);
        let right = (b - m) / 6.0 * (fm + 4.0 * frm + fb);
        let delta = left + right - whole;
        if depth == 0 || delta.abs() <= 15.0 * eps {
            return left + right + delta / 15.0;
        }
        refine(f, a, m, fa, flm, fm, left, eps * 0.5, depth - 1)
            + refine(f, m, b, fm, frm, fb, right, eps * 0.5, depth - 1)
    }
    refine(f, a, b, fa, fm, fb, whole, eps, depth)
}

fn cosine_integral(x: f64) -> Option<f64> {
    if !x.is_finite() || x <= 0.0 {
        return None;
    }
    let value = if x <= 20.0 {
        let mut sum = 0.0;
        let mut term = -x * x / 4.0;
        for k in 1..=100 {
            sum += term;
            if term.abs() <= 1e-16 * sum.abs().max(1.0) {
                break;
            }
            let kf = k as f64;
            term *= -x * x * kf / ((kf + 1.0) * (2.0 * kf + 2.0) * (2.0 * kf + 1.0));
        }
        0.5772156649015329 + x.ln() + sum
    } else {
        let mut s1 = 0.0;
        let mut term = 1.0 / x;
        let mut previous = f64::INFINITY;
        let mut k = 0i32;
        while term.abs() < previous {
            s1 += term;
            previous = term.abs();
            let kf = k as f64;
            term *= -(2.0 * kf + 1.0) * (2.0 * kf + 2.0) / (x * x);
            k += 1;
        }
        let mut s2 = 0.0;
        let mut term = 1.0 / (x * x);
        let mut previous = f64::INFINITY;
        let mut k = 0i32;
        while term.abs() < previous {
            s2 += term;
            previous = term.abs();
            let kf = k as f64;
            term *= -(2.0 * kf + 2.0) * (2.0 * kf + 3.0) / (x * x);
            k += 1;
        }
        x.sin() * s1 - x.cos() * s2
    };
    value.is_finite().then_some(value)
}

fn sine_integral(x: f64) -> Option<f64> {
    if !x.is_finite() {
        return None;
    }
    if x < 0.0 {
        return sine_integral(-x).map(|v| -v);
    }
    if x == 0.0 {
        return Some(0.0);
    }
    let value = if x <= 20.0 {
        let mut sum = x;
        let mut term = x;
        for k in 0..=150 {
            let kf = k as f64;
            term *= -x * x * (2.0 * kf + 1.0)
                / ((2.0 * kf + 3.0) * (2.0 * kf + 3.0) * (2.0 * kf + 2.0));
            sum += term;
            if term.abs() <= 1e-16 * sum.abs().max(1.0) {
                break;
            }
        }
        sum
    } else {
        let mut s1 = 0.0;
        let mut term = 1.0 / x;
        let mut previous = f64::INFINITY;
        let mut k = 0i32;
        while term.abs() < previous {
            s1 += term;
            previous = term.abs();
            let kf = k as f64;
            term *= -(2.0 * kf + 1.0) * (2.0 * kf + 2.0) / (x * x);
            k += 1;
        }
        let mut s2 = 0.0;
        let mut term = 1.0 / (x * x);
        let mut previous = f64::INFINITY;
        let mut k = 0i32;
        while term.abs() < previous {
            s2 += term;
            previous = term.abs();
            let kf = k as f64;
            term *= -(2.0 * kf + 2.0) * (2.0 * kf + 3.0) / (x * x);
            k += 1;
        }
        std::f64::consts::FRAC_PI_2 - x.cos() * s1 - x.sin() * s2
    };
    value.is_finite().then_some(value)
}

fn into_float_env(e: &Expr, vars: &[(&str, f64)]) -> Option<f64> {
    match e {
        Expr::Num(n, d) => {
            if *d == 0 {
                None
            } else {
                Some(*n as f64 / *d as f64)
            }
        }
        Expr::Float(v) => Some(*v),
        Expr::Sym(s) => {
            if let Some((_, v)) = vars.iter().find(|(name, _)| *name == s.as_str()) {
                return Some(*v);
            }
            match s.as_str() {
                "%pi" | "pi" => Some(std::f64::consts::PI),
                "%e" | "e" => Some(std::f64::consts::E),
                _ => None,
            }
        }
        Expr::Add(items) => {
            let mut sum = 0.0;
            for item in items {
                sum += into_float_env(item, vars)?;
            }
            Some(sum)
        }
        Expr::Mul(items) => {
            let mut prod = 1.0;
            for item in items {
                prod *= into_float_env(item, vars)?;
            }
            Some(prod)
        }
        Expr::Pow(a, b) => {
            let av = into_float_env(a, vars)?;
            let bv = into_float_env(b, vars)?;
            let v = av.powf(bv);
            if v.is_nan() { None } else { Some(v) }
        }
        Expr::Call(name, args) => {
            if name.eq_ignore_ascii_case("atan2") && args.len() == 2 {
                let y = into_float_env(&args[0], vars)?;
                let x = into_float_env(&args[1], vars)?;
                let v = y.atan2(x);
                return v.is_finite().then_some(v);
            }
            if (name.eq_ignore_ascii_case("ci") || name.eq_ignore_ascii_case("si"))
                && args.len() == 1
            {
                let x = into_float_env(&args[0], vars)?;
                return if name.eq_ignore_ascii_case("ci") {
                    cosine_integral(x)
                } else {
                    sine_integral(x)
                };
            }
            if name.eq_ignore_ascii_case("appell_f1") && args.len() == 6 {
                let a = into_float_env(&args[0], vars)?;
                let b1 = into_float_env(&args[1], vars)?;
                let b2 = into_float_env(&args[2], vars)?;
                let c = into_float_env(&args[3], vars)?;
                let x = into_float_env(&args[4], vars)?;
                let y = into_float_env(&args[5], vars)?;
                return appell_f1_float(a, b1, b2, c, x, y);
            }
            if args.len() != 1 {
                return None;
            }
            let x = into_float_env(&args[0], vars)?;
            let v = match name.as_str() {
                "sin" => x.sin(),
                "cos" => x.cos(),
                "tan" => x.tan(),
                "asin" | "arcsin" => x.asin(),
                "acos" | "arccos" => x.acos(),
                "atan" | "arctan" => x.atan(),
                "sinh" => x.sinh(),
                "cosh" => x.cosh(),
                "tanh" => x.tanh(),
                "exp" => x.exp(),
                "log" | "ln" => x.ln(),
                "sqrt" => x.sqrt(),
                "abs" => x.abs(),
                "floor" => x.floor(),
                "ceiling" | "ceil" => x.ceil(),
                "round" => x.round(),
                _ => return None,
            };
            if v.is_nan() { None } else { Some(v) }
        }
        _ => None,
    }
}

fn into_float(e: &Expr) -> Option<f64> {
    into_float_env(e, &[])
}

pub fn numeric_eval(e: &Expr) -> Option<f64> {
    into_float_env(e, &[])
}

/// Numeric evaluation with variable bindings, used for plot sampling.
pub fn numeric_eval_with(e: &Expr, vars: &[(&str, f64)]) -> Option<f64> {
    into_float_env(e, vars)
}

fn split_rational_coeff(term: &Expr) -> Option<((i128, i128), Expr)> {
    match term {
        Expr::Mul(items) => {
            let mut coeff = (1i128, 1i128);
            let mut rest = Vec::new();
            for item in items {
                match item {
                    Expr::Num(n, d) => {
                        coeff = rat_mul(coeff, (*n, *d))?;
                    }
                    Expr::Float(_) => return None,
                    _ => rest.push(item.clone()),
                }
            }
            let base = match rest.len() {
                0 => num(1),
                1 => rest.remove(0),
                _ => Expr::Mul(rest),
            };
            if base.is_number() {
                match base {
                    Expr::Num(n, d) => Some((rat_mul(coeff, (n, d))?, num(1))),
                    _ => Some((coeff, base)),
                }
            } else {
                Some((coeff, base))
            }
        }
        Expr::Num(n, d) => Some(((*n, *d), num(1))),
        Expr::Float(_) => None,
        _ => Some(((1, 1), term.clone())),
    }
}

fn term_degree(e: &Expr) -> i64 {
    match e {
        Expr::Num(_, _) | Expr::Float(_) => 0,
        Expr::Sym(_) => 1,
        Expr::Add(items) => items.iter().map(term_degree).max().unwrap_or(0),
        Expr::Mul(items) => items.iter().map(term_degree).sum(),
        Expr::Pow(base, exp) => {
            if let Some(n) = exp.as_int() {
                if n >= 0 && n <= 64 {
                    term_degree(base) * n as i64
                } else {
                    1
                }
            } else {
                1
            }
        }
        Expr::Call(_, _) => 1,
        Expr::List(_)
        | Expr::Matrix(_)
        | Expr::Eq(_, _)
        | Expr::Assign(_, _)
        | Expr::FuncDef(_, _, _)
        | Expr::Dot(_, _) => 0,
    }
}

fn compare_add_terms(a: &Expr, b: &Expr) -> Ordering {
    let da = term_degree(a);
    let db = term_degree(b);
    db.cmp(&da)
        .then_with(|| crate::format::plain(a).cmp(&crate::format::plain(b)))
}

pub fn simplify_add(raw: Vec<Expr>) -> Expr {
    let mut flat = Vec::new();
    for e in raw {
        match e {
            Expr::Add(inner) => flat.extend(inner),
            other => flat.push(other),
        }
    }

    let mut rat_const = (0i128, 1i128);
    let mut float_const = 0.0f64;
    let mut has_float_const = false;
    let mut grouped: Vec<(Expr, (i128, i128))> = Vec::new();
    let mut plain: Vec<Expr> = Vec::new();

    for term in flat {
        match term {
            Expr::Num(n, d) => {
                if let Some(sum) = rat_add(rat_const, (n, d)) {
                    rat_const = sum;
                } else {
                    float_const += n as f64 / d as f64;
                    has_float_const = true;
                }
            }
            Expr::Float(v) => {
                float_const += v;
                has_float_const = true;
            }
            other => {
                if let Some((coeff, base)) = split_rational_coeff(&other) {
                    if coeff.0 == 0 {
                        continue;
                    }
                    if base.is_one() {
                        if let Some(sum) = rat_add(rat_const, coeff) {
                            rat_const = sum;
                        } else {
                            float_const += coeff.0 as f64 / coeff.1 as f64;
                            has_float_const = true;
                        }
                        continue;
                    }
                    if let Some(pos) = grouped.iter().position(|(b, _)| *b == base) {
                        if let Some(sum) = rat_add(grouped[pos].1, coeff) {
                            grouped[pos].1 = sum;
                        } else {
                            plain.push(other);
                        }
                    } else {
                        grouped.push((base, coeff));
                    }
                } else {
                    plain.push(other);
                }
            }
        }
    }

    let mut terms: Vec<Expr> = Vec::new();
    for (base, coeff) in grouped {
        if coeff.0 == 0 {
            continue;
        }
        if coeff == (1, 1) {
            terms.push(base);
        } else if base.is_one() {
            if let Some(sum) = rat_add(rat_const, coeff) {
                rat_const = sum;
            } else {
                float_const += coeff.0 as f64 / coeff.1 as f64;
                has_float_const = true;
            }
        } else {
            terms.push(simplify_mul(vec![int_expr(coeff), base]));
        }
    }
    if rat_const.0 != 0 {
        terms.push(int_expr(rat_const));
    }
    if has_float_const && float_const != 0.0 {
        terms.push(flo(float_const));
    }
    terms.extend(plain);

    terms.sort_by(compare_add_terms);
    match terms.len() {
        0 => num(0),
        1 => terms.remove(0),
        _ => Expr::Add(terms),
    }
}

fn factor_sort_key(e: &Expr) -> String {
    match e {
        Expr::Num(_, _) | Expr::Float(_) => "0".to_string(),
        Expr::Sym(s) => format!("1:{}", s),
        Expr::Pow(b, _) => format!("1:{}", crate::format::plain(b)),
        Expr::Call(n, _) => format!("2:{}", n),
        _ => format!("3:{}", crate::format::plain(e)),
    }
}

pub fn simplify_mul(raw: Vec<Expr>) -> Expr {
    let mut flat = Vec::new();
    for e in raw {
        match e {
            Expr::Mul(inner) => flat.extend(inner),
            other => flat.push(other),
        }
    }

    if flat.len() >= 2 && flat.iter().any(|e| e.contains_symbol("%i")) {
        let mut product = Some(((1i128, 1i128), (0i128, 1i128)));
        for factor in &flat {
            product = match (product, crate::complex::gaussian(factor)) {
                (Some(acc), Some(value)) => crate::complex::gaussian_mul(acc, value),
                _ => None,
            };
            if product.is_none() {
                break;
            }
        }
        if let Some(value) = product {
            return crate::complex::gaussian_expr(value);
        }
    }

    let mut rat_coeff = (1i128, 1i128);
    let mut float_coeff: Option<f64> = None;
    let mut factors: Vec<Expr> = Vec::new();

    for factor in flat {
        match factor {
            Expr::Num(n, d) => {
                if let Some(prod) = rat_mul(rat_coeff, (n, d)) {
                    rat_coeff = prod;
                } else {
                    float_coeff = Some(
                        float_coeff.unwrap_or(1.0)
                            * (rat_coeff.0 as f64 / rat_coeff.1 as f64)
                            * (n as f64 / d as f64),
                    );
                    rat_coeff = (1, 1);
                }
            }
            Expr::Float(v) => {
                float_coeff = Some(
                    float_coeff.unwrap_or(1.0) * (rat_coeff.0 as f64 / rat_coeff.1 as f64) * v,
                );
                rat_coeff = (1, 1);
            }
            other => factors.push(other),
        }
    }

    if rat_coeff.0 == 0 || matches!(float_coeff, Some(v) if v == 0.0) {
        return num(0);
    }

    let lead = if let Some(mut v) = float_coeff {
        v *= rat_coeff.0 as f64 / rat_coeff.1 as f64;
        if factors.is_empty() {
            return flo(v);
        }
        Some(flo(v))
    } else if rat_coeff != (1, 1) {
        Some(int_expr(rat_coeff))
    } else {
        None
    };

    let mut grouped: Vec<(Expr, Expr)> = Vec::new();
    for factor in factors {
        let (base, exp) = match factor {
            Expr::Pow(b, e) => (*b, *e),
            other => (other, num(1)),
        };
        if let Some(entry) = grouped.iter_mut().find(|(b, _)| *b == base) {
            entry.1 = simplify_add(vec![entry.1.clone(), exp]);
        } else {
            grouped.push((base, exp));
        }
    }

    let mut rest = Vec::new();
    for (base, exp) in grouped {
        if exp.is_zero() {
            continue;
        }
        let p = if exp.is_one() {
            base
        } else {
            simplify_pow(base, exp)
        };
        if p.is_zero() {
            return num(0);
        }
        if p.is_one() {
            continue;
        }
        rest.push(p);
    }
    rest.sort_by_key(factor_sort_key);

    let mut out = Vec::new();
    if let Some(l) = lead {
        if l.is_zero() {
            return num(0);
        }
        out.push(l);
    }
    out.extend(rest);
    match out.len() {
        0 => num(1),
        1 => out.remove(0),
        _ => Expr::Mul(out),
    }
}

pub fn simplify_pow(base: Expr, exp: Expr) -> Expr {
    if exp.is_zero() {
        return num(1);
    }
    if exp.is_one() {
        return base;
    }
    if base.is_one() {
        return num(1);
    }
    if base.is_zero() {
        if let Some((n, _d)) = exp.as_rational() {
            if n > 0 {
                return num(0);
            }
            if n == 0 {
                return num(1);
            }
        }
        return pow(base, exp);
    }

    if base.contains_symbol("%i") {
        if let Some(n) = exp.as_int() {
            if n.abs() <= 64 {
                if let Some(value) = crate::complex::gaussian(&base) {
                    if let Some(power) = crate::complex::gaussian_pow(value, n) {
                        return crate::complex::gaussian_expr(power);
                    }
                }
            }
        }
    }

    if base.is_number() && exp.is_number() {
        if let (Some(b), Some(e)) = (into_float(&base), into_float(&exp)) {
            if matches!(base, Expr::Float(_)) || matches!(exp, Expr::Float(_)) {
                let v = b.powf(e);
                if !v.is_nan() {
                    return flo(v);
                }
            }
        }
        if let (Expr::Num(bn, bd), Expr::Num(en, ed)) = (&base, &exp) {
            if *ed == 1 {
                if let Some(r) = rat_pow((*bn, *bd), *en) {
                    return int_expr(r);
                }
                return flo((*bn as f64 / *bd as f64).powf(*en as f64));
            }
            // Exact square roots of rationals whenever possible.
            if *ed == 2 {
                if *bn < 0 {
                    let positive = simplify_pow(Expr::Num(-*bn, *bd), rat(1, 2));
                    return simplify_mul(vec![positive, sym("%i")]);
                }
                if let Some(r) = sqrt_rational(*bn, *bd) {
                    if *en == 1 {
                        return int_expr(r);
                    }
                    if let Some(p) = rat_pow(r, *en) {
                        return int_expr(p);
                    }
                }
                if *en == 1 {
                    let (on, inn) = extract_square(*bn as u128);
                    let (od, ind) = extract_square(*bd as u128);
                    if (on != 1 || od != 1) && inn > 0 && ind > 0 {
                        let outside = rat(on as i128, od as i128);
                        let inside = rat(inn as i128, ind as i128);
                        if inside.is_one() {
                            return outside;
                        }
                        let root = simplify_pow(inside, rat(1, 2));
                        return simplify_mul(vec![outside, root]);
                    }
                }
            }
            return pow(base, exp);
        }
    }

    // Powers of i.
    if let Expr::Sym(ref s) = base {
        if s == "%i" {
            if let Some(n) = exp.as_int() {
                let m = ((n % 4) + 4) % 4;
                return match m {
                    0 => num(1),
                    1 => sym("%i"),
                    2 => num(-1),
                    _ => mul(vec![num(-1), sym("%i")]),
                };
            }
        }
    }

    // (a^b)^n with integer outer exponent.
    if let Expr::Pow(inner_base, inner_exp) = &base {
        if let Some(n) = exp.as_int() {
            if n.abs() <= 32 {
                let new_exp = simplify_mul(vec![(**inner_exp).clone(), num(n)]);
                return simplify_pow((**inner_base).clone(), new_exp);
            }
        }
    }

    // (a*b)^n distributes for reasonable integer exponents.
    if let Expr::Mul(items) = &base {
        if let Some(n) = exp.as_int() {
            if n.abs() <= 12 {
                let parts = items
                    .iter()
                    .map(|f| simplify_pow(f.clone(), num(n)))
                    .collect();
                return simplify_mul(parts);
            }
        }
    }

    if let Expr::Sym(ref s) = base {
        if s == "%e" {
            if let Expr::Call(ref fname, ref args) = exp {
                if (fname == "log" || fname == "ln") && args.len() == 1 {
                    return args[0].clone();
                }
            }
        }
    }

    // Pull square numeric factors and signs out of square roots of products.
    if exp.as_rational() == Some((1, 2)) {
        if let Expr::Mul(items) = &base {
            let mut numeric = (1i128, 1i128);
            let mut symbolic = Vec::new();
            for item in items {
                if let Expr::Num(n, d) = item {
                    numeric = crate::ast::norm_rat(numeric.0 * n, numeric.1 * d);
                } else {
                    symbolic.push(item.clone());
                }
            }
            if !symbolic.is_empty() && (numeric.0 != 1 || numeric.1 != 1) {
                let (xn, xd) = numeric;
                let (on, inn) = extract_square(xn.unsigned_abs());
                let (od, ind) = extract_square(xd.unsigned_abs());
                let outside = crate::ast::norm_rat(on as i128, od as i128);
                let inside_abs = crate::ast::norm_rat(inn as i128, ind as i128);
                let negative = xn < 0;
                if (!negative && outside != (1, 1))
                    || (negative && inside_abs == (1, 1))
                {
                    let rest = simplify_mul(symbolic);
                    let inside = if negative {
                        simplify(&expand(&make_neg(rest)))
                    } else {
                        rest
                    };
                    let root = simplify_pow(inside, rat(1, 2));
                    let original = pow(base.clone(), exp.clone());
                    if !root.is_zero() && root != original {
                        return simplify_mul(vec![rat(outside.0, outside.1), root]);
                    }
                }
            }
        }
    }

    pow(base, exp)
}

fn pi_multiple(arg: &Expr) -> Option<(i128, i128)> {
    match arg {
        Expr::Sym(s) if s == "%pi" || s == "pi" => Some((1, 1)),
        Expr::Mul(items) => {
            let mut coeff = (1i128, 1i128);
            let mut pi_count = 0usize;
            for item in items {
                match item {
                    Expr::Num(n, d) => coeff = rat_mul(coeff, (*n, *d))?,
                    Expr::Sym(s) if s == "%pi" || s == "pi" => pi_count += 1,
                    _ => return None,
                }
            }
            if pi_count == 1 { Some(coeff) } else { None }
        }
        _ => None,
    }
}

fn imaginary_pi_multiple(arg: &Expr) -> Option<(i128, i128)> {
    let Expr::Mul(items) = arg else {
        return None;
    };
    let mut coeff = (1i128, 1i128);
    let mut pi_count = 0usize;
    let mut i_count = 0usize;
    for item in items {
        match item {
            Expr::Num(n, d) => coeff = rat_mul(coeff, (*n, *d))?,
            Expr::Sym(s) if s == "%pi" || s == "pi" => pi_count += 1,
            Expr::Sym(s) if s == "%i" => i_count += 1,
            _ => return None,
        }
    }
    if pi_count == 1 && i_count == 1 { Some(coeff) } else { None }
}

fn sqrt_over_two(k: i128, negative: bool) -> Expr {
    let root = simplify_pow(num(k), rat(1, 2));
    let val = simplify_mul(vec![root, rat(1, 2)]);
    if negative {
        simplify_mul(vec![num(-1), val])
    } else {
        val
    }
}

fn sin_pi_ratio(qn: i128, qd: i128) -> Option<Expr> {
    if qd == 0 {
        return None;
    }
    let (qn, qd) = crate::ast::norm_rat(qn, qd);
    let period = 2 * qd;
    let n = ((qn % period) + period) % period;
    // Use helper equalities to avoid floating point.
    let is = |num_: i128, den: i128| n * den == num_ * qd;
    let val = if is(0, 1) || is(1, 1) {
        num(0)
    } else if is(1, 2) {
        num(1)
    } else if is(3, 2) {
        num(-1)
    } else if is(1, 6) || is(5, 6) {
        rat(1, 2)
    } else if is(7, 6) || is(11, 6) {
        rat(-1, 2)
    } else if is(1, 4) || is(3, 4) {
        sqrt_over_two(2, false)
    } else if is(5, 4) || is(7, 4) {
        sqrt_over_two(2, true)
    } else if is(1, 3) || is(2, 3) {
        sqrt_over_two(3, false)
    } else if is(4, 3) || is(5, 3) {
        sqrt_over_two(3, true)
    } else {
        return None;
    };
    Some(val)
}

fn sin_of_pi_multiple(q: (i128, i128)) -> Option<Expr> {
    sin_pi_ratio(q.0, q.1)
}

fn cos_of_pi_multiple(q: (i128, i128)) -> Option<Expr> {
    // cos(q*pi) = sin((q + 1/2)*pi)
    let n = q.0.checked_mul(2)?.checked_add(q.1)?;
    sin_pi_ratio(n, q.1.checked_mul(2)?)
}

fn negated(e: &Expr) -> Option<Expr> {
    let (is_neg, positive) = split_sign(e);
    if is_neg {
        Some(simplify_mul(vec![num(-1), positive]))
    } else {
        None
    }
}

pub fn simplify_call(name: &str, args: Vec<Expr>) -> Expr {
    let lname = name.to_ascii_lowercase();
    if args.iter().any(|a| a.contains_float()) {
        if let Some(v) = into_float(&call(name, args.clone())) {
            return flo(v);
        }
        if args.iter().any(|a| a.contains_symbol("%i")) {
            let expr = call(name, args.clone());
            if let Some(value) = crate::complex::eval_complex(&expr, &[]) {
                return crate::complex::complex_to_expr(value);
            }
        }
    }
    match lname.as_str() {
        "re" | "real" | "realpart" if args.len() == 1 => {
            crate::complex::real_part_expr(&args[0])
        }
        "im" | "imag" | "imagpart" if args.len() == 1 => {
            crate::complex::imag_part_expr(&args[0])
        }
        "conj" | "conjugate" if args.len() == 1 => {
            crate::complex::conjugate_expr(&args[0])
        }
        "arg" | "carg" | "principal_arg" | "argument" if args.len() == 1 => {
            crate::complex::argument_expr(&args[0])
        }
        "sqrt" if args.len() == 1 => simplify_pow(args[0].clone(), rat(1, 2)),
        "ln" if args.len() == 1 => simplify_call("log", args),
        "arcsin" if args.len() == 1 => simplify_call("asin", args),
        "arccos" if args.len() == 1 => simplify_call("acos", args),
        "arctan" if args.len() == 1 => simplify_call("atan", args),
        "factorial" if args.len() == 1 => {
            if let Some(n) = args[0].as_int() {
                if n >= 0 && n <= 34 {
                    let mut acc: i128 = 1;
                    let mut ok = true;
                    for k in 2..=n {
                        if let Some(v) = acc.checked_mul(k) {
                            acc = v;
                        } else {
                            ok = false;
                            break;
                        }
                    }
                    if ok {
                        return num(acc);
                    }
                }
                if n >= 0 && n <= 170 {
                    let mut acc = 1.0f64;
                    for k in 2..=n {
                        acc *= k as f64;
                    }
                    return flo(acc);
                }
            }
            call("factorial", args)
        }
        "floor" | "ceiling" | "ceil" if args.len() == 1 => {
            if let Some((n, d)) = args[0].as_rational() {
                if d != 0 {
                    let floor = if n >= 0 { n / d } else { -(((-n) + d - 1) / d) };
                    if lname == "floor" {
                        return num(floor);
                    }
                    if n % d == 0 {
                        return num(floor);
                    }
                    return num(floor + 1);
                }
            }
            call(name, args)
        }
        "abs" | "cabs" if args.len() == 1 => {
            if args[0].contains_symbol("%i") {
                return crate::complex::modulus_expr(&args[0]);
            }
            if let Some((n, d)) = args[0].as_rational() {
                return if n < 0 { rat(-n, d) } else { rat(n, d) };
            }
            if let Expr::Float(v) = args[0] {
                return flo(v.abs());
            }
            if let Some(pos) = negated(&args[0]) {
                return pos;
            }
            call("abs", args)
        }
        "sin" | "cos" if args.len() == 1 => {
            let arg = &args[0];
            if arg.contains_symbol("%i") {
                if let Some((u, v)) = crate::complex::split_complex_parts(arg) {
                    if u.is_zero() && !v.is_zero() {
                        if lname == "sin" {
                            return simplify_mul(vec![
                                sym("%i"),
                                simplify_call("sinh", vec![v]),
                            ]);
                        }
                        return simplify_call("cosh", vec![v]);
                    }
                }
            }
            if arg.is_zero() {
                return if lname == "sin" { num(0) } else { num(1) };
            }
            if let Some(q) = pi_multiple(arg) {
                let exact = if lname == "sin" {
                    sin_of_pi_multiple(q)
                } else {
                    cos_of_pi_multiple(q)
                };
                if let Some(v) = exact {
                    return v;
                }
            }
            if let Some(pos) = negated(arg) {
                if lname == "sin" {
                    return simplify_mul(vec![num(-1), call("sin", vec![pos])]);
                }
                return call("cos", vec![pos]);
            }
            call(&lname, args)
        }
        "tan" if args.len() == 1 => {
            let arg = &args[0];
            if arg.contains_symbol("%i") {
                if let Some((u, v)) = crate::complex::split_complex_parts(arg) {
                    if u.is_zero() && !v.is_zero() {
                        return simplify_mul(vec![
                            sym("%i"),
                            simplify_call("tanh", vec![v]),
                        ]);
                    }
                }
            }
            if arg.is_zero() {
                return num(0);
            }
            if let Some(q) = pi_multiple(arg) {
                if let Some(s) = sin_of_pi_multiple(q) {
                    if !s.is_zero() {
                        if let Some(c) = cos_of_pi_multiple(q) {
                            if !c.is_zero() {
                                return simplify_mul(vec![s, simplify_pow(c, num(-1))]);
                            }
                        }
                    }
                }
            }
            if let Some(pos) = negated(arg) {
                return simplify_mul(vec![num(-1), call("tan", vec![pos])]);
            }
            call("tan", args)
        }
        "exp" if args.len() == 1 => {
            let arg = &args[0];
            if arg.is_zero() {
                return num(1);
            }
            if let Expr::Call(fname, fargs) = arg {
                if (fname == "log" || fname == "ln") && fargs.len() == 1 {
                    return fargs[0].clone();
                }
            }
            if let Some(q) = imaginary_pi_multiple(arg) {
                if let (Some(c), Some(s)) = (cos_of_pi_multiple(q), sin_of_pi_multiple(q)) {
                    return simplify_add(vec![c, simplify_mul(vec![sym("%i"), s])]);
                }
            }
            call("exp", args)
        }
        "log" if args.len() == 1 => {
            let arg = &args[0];
            if arg.is_one() {
                return num(0);
            }
            if let Some((a, b)) = crate::complex::gaussian(arg) {
                if a.0 < 0 && b.0 == 0 {
                    let positive = Expr::Num(-a.0, a.1);
                    return simplify_add(vec![
                        simplify_call("log", vec![positive]),
                        simplify_mul(vec![sym("%i"), sym("%pi")]),
                    ]);
                }
                if a.0 == 0 && b.0 != 0 {
                    let abs_b = Expr::Num(b.0.abs(), b.1);
                    let half_pi = simplify_mul(vec![rat(1, 2), sym("%pi")]);
                    let imag = if b.0 > 0 {
                        simplify_mul(vec![sym("%i"), half_pi])
                    } else {
                        simplify_mul(vec![num(-1), sym("%i"), half_pi])
                    };
                    let real = simplify_call("log", vec![abs_b]);
                    return if real.is_zero() {
                        imag
                    } else {
                        simplify_add(vec![real, imag])
                    };
                }
                if a.0 != 0 && b.0 != 0 {
                    let norm = simplify_add(vec![
                        simplify_pow(rat(a.0, a.1), num(2)),
                        simplify_pow(rat(b.0, b.1), num(2)),
                    ]);
                    let real = simplify_mul(vec![
                        rat(1, 2),
                        simplify_call("log", vec![norm]),
                    ]);
                    let imag = simplify_mul(vec![
                        sym("%i"),
                        crate::complex::argument_expr(arg),
                    ]);
                    return simplify_add(vec![real, imag]);
                }
            }
            if let Expr::Float(v) = arg {
                if *v < 0.0 {
                    return simplify_add(vec![
                        flo(v.abs().ln()),
                        simplify_mul(vec![sym("%i"), sym("%pi")]),
                    ]);
                }
            }
            if let Expr::Sym(s) = arg {
                if s == "%e" || s == "e" {
                    return num(1);
                }
            }
            if let Expr::Pow(base, exponent) = arg {
                if let Expr::Sym(s) = &**base {
                    if s == "%e" || s == "e" {
                        return (**exponent).clone();
                    }
                }
            }
            if let Expr::Call(fname, fargs) = arg {
                if fname == "exp" && fargs.len() == 1 {
                    return fargs[0].clone();
                }
            }
            call("log", args)
        }
        "asin" | "atan" | "sinh" | "tanh" if args.len() == 1 => {
            if args[0].contains_symbol("%i") && (lname == "sinh" || lname == "tanh") {
                if let Some((u, v)) = crate::complex::split_complex_parts(&args[0]) {
                    if u.is_zero() && !v.is_zero() {
                        if lname == "sinh" {
                            return simplify_mul(vec![
                                sym("%i"),
                                simplify_call("sin", vec![v]),
                            ]);
                        }
                        return simplify_mul(vec![
                            sym("%i"),
                            simplify_call("tan", vec![v]),
                        ]);
                    }
                }
            }
            if args[0].is_zero() {
                return num(0);
            }
            if let Some(pos) = negated(&args[0]) {
                return simplify_mul(vec![num(-1), call(&lname, vec![pos])]);
            }
            call(&lname, args)
        }
        "acos" if args.len() == 1 => {
            if args[0].is_one() {
                return num(0);
            }
            call("acos", args)
        }
        "cosh" if args.len() == 1 => {
            if args[0].contains_symbol("%i") {
                if let Some((u, v)) = crate::complex::split_complex_parts(&args[0]) {
                    if u.is_zero() && !v.is_zero() {
                        return simplify_call("cos", vec![v]);
                    }
                }
            }
            if args[0].is_zero() {
                return num(1);
            }
            if let Some(pos) = negated(&args[0]) {
                return call("cosh", vec![pos]);
            }
            call("cosh", args)
        }
        _ => call(name, args),
    }
}

pub fn simplify(e: &Expr) -> Expr {
    match e {
        Expr::Num(_, _) | Expr::Float(_) | Expr::Sym(_) => e.clone(),
        Expr::Add(items) => simplify_add(items.iter().map(simplify).collect()),
        Expr::Mul(items) => simplify_mul(items.iter().map(simplify).collect()),
        Expr::Pow(a, b) => simplify_pow(simplify(a), simplify(b)),
        Expr::Dot(a, b) => {
            let a = simplify(a);
            let b = simplify(b);
            if a.is_number() && b.is_number() {
                simplify_mul(vec![a, b])
            } else {
                Expr::Dot(Box::new(a), Box::new(b))
            }
        }
        Expr::Call(name, args) => simplify_call(name, args.iter().map(simplify).collect()),
        Expr::List(items) => Expr::List(items.iter().map(simplify).collect()),
        Expr::Matrix(rows) => Expr::Matrix(
            rows.iter()
                .map(|row| row.iter().map(simplify).collect())
                .collect(),
        ),
        Expr::Eq(a, b) => eq(simplify(a), simplify(b)),
        Expr::Assign(name, rhs) => Expr::Assign(name.clone(), Box::new(simplify(rhs))),
        Expr::FuncDef(name, params, rhs) => {
            Expr::FuncDef(name.clone(), params.clone(), Box::new(simplify(rhs)))
        }
    }
}

pub fn expand(e: &Expr) -> Expr {
    let expanded = match e {
        Expr::Add(items) => Expr::Add(items.iter().map(expand).collect()),
        Expr::Mul(items) => {
            let factors: Vec<Expr> = items.iter().map(expand).collect();
            let mut acc = vec![num(1)];
            for factor in factors {
                let terms = match factor {
                    Expr::Add(inner) => inner,
                    other => vec![other],
                };
                let mut next = Vec::new();
                for a in &acc {
                    for t in &terms {
                        next.push(simplify_mul(vec![a.clone(), t.clone()]));
                    }
                }
                acc = next;
            }
            if acc.len() <= 1 {
                acc.pop().unwrap_or_else(|| num(1))
            } else {
                simplify_add(acc)
            }
        }
        Expr::Pow(base, exp) => {
            let b = expand(base);
            if let Some(n) = exp.as_int() {
                if n >= 0 && n <= 12 {
                    if n == 0 {
                        num(1)
                    } else {
                        let mut power = b.clone();
                        for _ in 1..n {
                            power = Expr::Mul(vec![power, b.clone()]);
                        }
                        return expand(&power);
                    }
                } else {
                    simplify_pow(b, (**exp).clone())
                }
            } else {
                simplify_pow(b, (**exp).clone())
            }
        }
        Expr::Dot(a, b) => Expr::Dot(Box::new(expand(a)), Box::new(expand(b))),
        Expr::Call(name, args) => Expr::Call(name.clone(), args.iter().map(expand).collect()),
        Expr::List(items) => Expr::List(items.iter().map(expand).collect()),
        Expr::Matrix(rows) => Expr::Matrix(
            rows.iter()
                .map(|row| row.iter().map(expand).collect())
                .collect(),
        ),
        Expr::Eq(a, b) => Expr::Eq(Box::new(expand(a)), Box::new(expand(b))),
        Expr::Assign(name, rhs) => Expr::Assign(name.clone(), Box::new(expand(rhs))),
        Expr::FuncDef(name, params, rhs) => {
            Expr::FuncDef(name.clone(), params.clone(), Box::new(expand(rhs)))
        }
        _ => e.clone(),
    };
    simplify(&expanded)
}

pub fn floatify(e: &Expr) -> Expr {
    if let Some(v) = into_float(e) {
        if !matches!(e, Expr::Num(_, _)) || true {
            return flo(v);
        }
    }
    if e.contains_symbol("%i") {
        if let Some(value) = crate::complex::eval_complex(e, &[]) {
            return crate::complex::complex_to_expr(value);
        }
    }
    match e {
        Expr::Sym(s) if s == "%pi" || s == "pi" => flo(std::f64::consts::PI),
        Expr::Sym(s) if s == "%e" || s == "e" => flo(std::f64::consts::E),
        Expr::Add(items) => simplify_add(items.iter().map(floatify).collect()),
        Expr::Mul(items) => simplify_mul(items.iter().map(floatify).collect()),
        Expr::Pow(a, b) => simplify_pow(floatify(a), floatify(b)),
        Expr::Dot(a, b) => Expr::Dot(Box::new(floatify(a)), Box::new(floatify(b))),
        Expr::Call(name, args) => simplify_call(name, args.iter().map(floatify).collect()),
        Expr::List(items) => Expr::List(items.iter().map(floatify).collect()),
        Expr::Matrix(rows) => Expr::Matrix(
            rows.iter()
                .map(|row| row.iter().map(floatify).collect())
                .collect(),
        ),
        Expr::Eq(a, b) => eq(floatify(a), floatify(b)),
        _ => e.clone(),
    }
}

/// True when the expression is the exact rational zero.
pub fn is_exact_zero(e: &Expr) -> bool {
    matches!(e, Expr::Num(0, _))
}

pub fn make_add(items: Vec<Expr>) -> Expr {
    simplify_add(items)
}

pub fn make_mul(items: Vec<Expr>) -> Expr {
    simplify_mul(items)
}

pub fn make_neg(e: Expr) -> Expr {
    match e {
        Expr::Add(items) => simplify_add(items.into_iter().map(make_neg).collect()),
        Expr::Num(n, d) => rat(-n, d),
        Expr::Float(v) => flo(-v),
        Expr::Mul(mut items) => {
            if let Some(first) = items.first_mut() {
                match first {
                    Expr::Num(n, _d) => *n = -*n,
                    Expr::Float(v) => *v = -*v,
                    _ => items.insert(0, num(-1)),
                }
            } else {
                items.push(num(-1));
            }
            simplify_mul(items)
        }
        other => simplify_mul(vec![num(-1), other]),
    }
}

pub fn make_sub(a: Expr, b: Expr) -> Expr {
    simplify_add(vec![a, make_neg(b)])
}

pub fn make_div(a: Expr, b: Expr) -> Expr {
    simplify_mul(vec![a, simplify_pow(b, num(-1))])
}

pub fn make_pow(a: Expr, b: Expr) -> Expr {
    simplify_pow(a, b)
}

pub fn add_simplified(items: Vec<Expr>) -> Expr {
    simplify_add(items)
}

// Keep `add` import used when compiling with no optimisations on some toolchains.
#[allow(dead_code)]
fn _keep_import(e: Expr) -> Expr {
    add(vec![e])
}
