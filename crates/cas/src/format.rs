//! Plain-text and LaTeX output for expressions.

use crate::ast::{Expr, split_sign};

fn format_float(v: f64) -> String {
    if !v.is_finite() {
        return if v.is_nan() {
            "undefined".to_string()
        } else if v.is_sign_negative() {
            "-inf".to_string()
        } else {
            "inf".to_string()
        };
    }
    if v == 0.0 {
        return "0".to_string();
    }
    let s = format!("{v}");
    if s == "-0" { "0".to_string() } else { s }
}

fn latex_float(v: f64) -> String {
    if !v.is_finite() {
        return if v.is_nan() {
            "\\mathrm{undefined}".to_string()
        } else if v.is_sign_negative() {
            "-\\infty".to_string()
        } else {
            "\\infty".to_string()
        };
    }
    let s = format_float(v);
    if let Some((mantissa, exponent)) = s.split_once('e') {
        format!("{} \\times 10^{{{}}}", mantissa, exponent)
    } else {
        s
    }
}

pub fn plain(e: &Expr) -> String {
    format_plain(e, 0)
}

fn format_plain(e: &Expr, prec: u8) -> String {
    match e {
        Expr::Num(n, d) => {
            if *d == 1 {
                n.to_string()
            } else {
                format!("{}/{}", n, d)
            }
        }
        Expr::Float(v) => format_float(*v),
        Expr::Sym(s) => s.clone(),
        Expr::Add(items) => {
            let mut out = String::new();
            for (i, item) in items.iter().enumerate() {
                let (neg, pos) = split_sign(item);
                if i == 0 {
                    if neg {
                        out.push('-');
                    }
                } else if neg {
                    out.push_str(" - ");
                } else {
                    out.push_str(" + ");
                }
                out.push_str(&format_plain(&pos, 1));
            }
            if prec > 1 && items.len() > 1 {
                format!("({})", out)
            } else {
                out
            }
        }
        Expr::Mul(items) => {
            if items.is_empty() {
                return "1".to_string();
            }
            let (neg, pos) = split_sign(e);
            let factors = match pos {
                Expr::Mul(inner) => inner,
                other => vec![other],
            };
            let mut coeff = (1i128, 1i128);
            let mut coeff_float: Option<f64> = None;
            let mut numer: Vec<String> = Vec::new();
            let mut denom: Vec<String> = Vec::new();
            for item in &factors {
                match item {
                    Expr::Num(n, d) => {
                        let g = crate::ast::norm_rat(
                            coeff.0.saturating_mul(*n),
                            coeff.1.saturating_mul(*d),
                        );
                        coeff = g;
                    }
                    Expr::Float(v) => {
                        coeff_float = Some(coeff_float.unwrap_or(1.0) * *v);
                    }
                    Expr::Pow(base, exp) => {
                        if let Some((n, d)) = exp.as_rational() {
                            if n < 0 && n != i128::MIN {
                                let positive = Expr::Num(-n, d);
                                let den_factor = if positive.is_one() {
                                    (**base).clone()
                                } else {
                                    Expr::Pow(base.clone(), Box::new(positive))
                                };
                                denom.push(format_plain(&den_factor, 3));
                                continue;
                            }
                        }
                        numer.push(format_plain(item, 3));
                    }
                    other => numer.push(format_plain(other, 3)),
                }
            }
            if let Some(v) = coeff_float {
                let scaled = v * (coeff.0 as f64 / coeff.1 as f64);
                numer.insert(0, format_float(scaled));
            } else {
                let (cn, cd) = crate::ast::norm_rat(coeff.0, coeff.1);
                if cd != 1 {
                    denom.insert(0, cd.to_string());
                }
                if cn != 1 || numer.is_empty() {
                    if !(cn == 1 && !numer.is_empty()) {
                        numer.insert(0, cn.to_string());
                    }
                }
                if cn == -1 && !numer.is_empty() && numer.first().map(String::as_str) == Some("-1")
                {
                    numer.remove(0);
                }
            }
            if numer.is_empty() {
                numer.push("1".to_string());
            }
            let num_str = numer.join("*");
            let mut out = if denom.is_empty() {
                num_str
            } else {
                let den_str = if denom.len() > 1 {
                    format!("({})", denom.join("*"))
                } else {
                    denom.remove(0)
                };
                format!("{}/{}", num_str, den_str)
            };
            if neg {
                out = format!("-{}", out);
            }
            if prec > 3 && factors.len() > 1 {
                out = format!("({})", out);
            }
            out
        }
        Expr::Dot(a, b) => {
            if prec > 3 {
                format!("({} . {})", format_plain(a, 3), format_plain(b, 3))
            } else {
                format!("{} . {}", format_plain(a, 3), format_plain(b, 3))
            }
        }
        Expr::Pow(base, exp) => {
            if let Some((n, d)) = exp.as_rational() {
                if n == 1 && d == 2 {
                    return format!("sqrt({})", plain(base));
                }
                if n == -1 && d == 2 {
                    return format!("1/sqrt({})", plain(base));
                }
            }
            let (neg, pos) = split_sign(exp);
            let exp_str = if neg {
                format!("-{}", format_plain(&pos, 3))
            } else {
                format_plain(&pos, 3)
            };
            let exp_str = if exp.as_rational().is_some_and(|(_, d)| d != 1) {
                format!("({})", exp_str)
            } else {
                exp_str
            };
            let base_str = match &**base {
                Expr::Add(_) | Expr::Mul(_) | Expr::Pow(_, _) => format!("({})", plain(base)),
                _ => plain(base),
            };
            let out = format!("{}^{}", base_str, exp_str);
            if prec > 3 { format!("({})", out) } else { out }
        }
        Expr::Call(name, args) => {
            let lname = name.to_ascii_lowercase();
            if lname == "factorial" && args.len() == 1 {
                let inner = format_plain(&args[0], 3);
                if matches!(args[0], Expr::Num(_, _) | Expr::Sym(_)) {
                    return format!("{}!", inner);
                }
                return format!("({})!", inner);
            }
            let rendered: Vec<String> = args.iter().map(|a| plain(a)).collect();
            format!("{}({})", name, rendered.join(", "))
        }
        Expr::List(items) => {
            let rendered: Vec<String> = items.iter().map(|a| plain(a)).collect();
            format!("[{}]", rendered.join(", "))
        }
        Expr::Matrix(rows) => {
            let rendered: Vec<String> = rows
                .iter()
                .map(|row| {
                    let cells: Vec<String> = row.iter().map(|c| plain(c)).collect();
                    format!("[{}]", cells.join(", "))
                })
                .collect();
            format!("matrix({})", rendered.join(", "))
        }
        Expr::Eq(a, b) => format!("{} = {}", plain(a), plain(b)),
        Expr::Assign(name, rhs) => format!("{} : {}", name, plain(rhs)),
        Expr::FuncDef(name, params, body) => {
            format!("{}({}) := {}", name, params.join(", "), plain(body))
        }
    }
}

pub fn latex(e: &Expr) -> String {
    latex_expr(e)
}

fn latex_num(n: i128, d: i128) -> String {
    if d == 1 {
        n.to_string()
    } else if d < 0 {
        format!("-\\frac{{{}}}{{{}}}", -n, -d)
    } else if n < 0 {
        format!("-\\frac{{{}}}{{{}}}", -n, d)
    } else {
        format!("\\frac{{{}}}{{{}}}", n, d)
    }
}

fn latex_sym(s: &str) -> String {
    match s {
        "%pi" | "pi" => "\\pi".to_string(),
        "%e" => "e".to_string(),
        "%i" | "i" => "i".to_string(),
        "inf" => "\\infty".to_string(),
        "minf" => "-\\infty".to_string(),
        "und" => "\\mathrm{und}".to_string(),
        "done" => "\\mathrm{done}".to_string(),
        "alpha" => "\\alpha".to_string(),
        "beta" => "\\beta".to_string(),
        "gamma" => "\\gamma".to_string(),
        "delta" => "\\delta".to_string(),
        "epsilon" => "\\epsilon".to_string(),
        "theta" => "\\theta".to_string(),
        "lambda" => "\\lambda".to_string(),
        "mu" => "\\mu".to_string(),
        "sigma" => "\\sigma".to_string(),
        "phi" => "\\phi".to_string(),
        "omega" => "\\omega".to_string(),
        _ => {
            if let Some(rest) = s.strip_prefix('%') {
                format!("\\mathrm{{{}}}", escape_tex(rest))
            } else {
                escape_tex(s)
            }
        }
    }
}

fn escape_tex(s: &str) -> String {
    let mut out = String::new();
    for c in s.chars() {
        match c {
            '_' => out.push_str("\\_"),
            '#' => out.push_str("\\#"),
            '%' => out.push_str("\\%"),
            '&' => out.push_str("\\&"),
            _ => out.push(c),
        }
    }
    out
}

fn needs_parens_latex(e: &Expr) -> bool {
    matches!(
        e,
        Expr::Add(_)
            | Expr::Mul(_)
            | Expr::Dot(_, _)
            | Expr::Eq(_, _)
            | Expr::Assign(_, _)
            | Expr::FuncDef(_, _, _)
    )
}

fn wrap_latex(e: &Expr) -> String {
    if needs_parens_latex(e) {
        format!("\\left({}\\right)", latex_expr(e))
    } else {
        latex_expr(e)
    }
}

fn latex_expr(e: &Expr) -> String {
    match e {
        Expr::Num(n, d) => latex_num(*n, *d),
        Expr::Float(v) => latex_float(*v),
        Expr::Sym(s) => latex_sym(s),
        Expr::Add(items) => {
            let mut out = String::new();
            for (i, item) in items.iter().enumerate() {
                let (neg, pos) = split_sign(item);
                if i == 0 {
                    if neg {
                        out.push('-');
                    }
                } else if neg {
                    out.push_str(" - ");
                } else {
                    out.push_str(" + ");
                }
                // An addition inside a product factor is handled as a product term here.
                out.push_str(&latex_term(&pos));
            }
            out
        }
        Expr::Mul(_) => latex_mul(e),
        Expr::Dot(a, b) => format!("{} \\cdot {}", wrap_latex(a), wrap_latex(b)),
        Expr::Pow(base, exp) => latex_pow(base, exp),
        Expr::Call(name, args) => latex_call(name, args),
        Expr::List(items) => {
            let rendered: Vec<String> = items.iter().map(latex_expr).collect();
            format!("\\left[{}\\right]", rendered.join(",\\;"))
        }
        Expr::Matrix(rows) => {
            let mut out = String::from("\\begin{pmatrix}");
            for (i, row) in rows.iter().enumerate() {
                if i > 0 {
                    out.push_str(" \\\\ ");
                }
                let cells: Vec<String> = row.iter().map(latex_expr).collect();
                out.push_str(&cells.join(" & "));
            }
            out.push_str("\\end{pmatrix}");
            out
        }
        Expr::Eq(a, b) => format!("{} = {}", latex_expr(a), latex_expr(b)),
        Expr::Assign(name, rhs) => {
            format!("\\mathrm{{{}}} := {}", escape_tex(name), latex_expr(rhs))
        }
        Expr::FuncDef(name, params, body) => {
            let names: Vec<String> = params.iter().map(|p| latex_sym(p)).collect();
            format!(
                "{}\\left({}\\right) := {}",
                latex_sym(name),
                names.join(", "),
                latex_expr(body)
            )
        }
    }
}

/// A term inside an addition: products are rendered without an extra outer pair of parentheses.
fn latex_term(e: &Expr) -> String {
    match e {
        Expr::Mul(_) => latex_mul(e),
        Expr::Add(_) => format!("\\left({}\\right)", latex_expr(e)),
        _ => latex_expr(e),
    }
}

fn latex_mul(e: &Expr) -> String {
    let (neg, pos) = split_sign(e);
    let items = match pos {
        Expr::Mul(inner) => inner,
        other => vec![other],
    };

    let mut coeff_n: i128 = 1;
    let mut coeff_d: i128 = 1;
    let mut coeff_float: Option<f64> = None;
    let mut numer: Vec<String> = Vec::new();
    let mut denom: Vec<String> = Vec::new();

    for item in &items {
        match item {
            Expr::Num(n, d) => {
                coeff_n = coeff_n.saturating_mul(*n);
                coeff_d = coeff_d.saturating_mul(*d);
                let g = crate::ast::gcd(coeff_n, coeff_d);
                if g != 0 {
                    coeff_n /= g;
                    coeff_d /= g;
                }
            }
            Expr::Float(v) => {
                coeff_float = Some(coeff_float.unwrap_or(1.0) * *v);
            }
            Expr::Pow(base, exp) => {
                if let Some((n, d)) = exp.as_rational() {
                    if n < 0 {
                        let abs_exp = Expr::Num(if n == i128::MIN { n } else { -n }, d);
                        denom.push(latex_pow_inner(base, &abs_exp));
                        continue;
                    }
                }
                numer.push(latex_pow_inner(base, exp));
            }
            other => numer.push(latex_factor(other)),
        }
    }

    if let Some(v) = coeff_float {
        if coeff_n != 1 || coeff_d != 1 {
            let scaled = v * (coeff_n as f64 / coeff_d as f64);
            numer.insert(0, latex_float(scaled));
        } else if v != 1.0 {
            numer.insert(0, latex_float(v));
        }
    } else {
        if coeff_d < 0 {
            coeff_d = -coeff_d;
            coeff_n = -coeff_n;
        }
        let g = crate::ast::gcd(coeff_n, coeff_d);
        if g != 0 {
            coeff_n /= g;
            coeff_d /= g;
        }
        if coeff_d != 1 {
            denom.push(coeff_d.to_string());
        }
        if coeff_n != 1 || (numer.is_empty() && denom.is_empty()) {
            let n = if coeff_n == 0 { 0 } else { coeff_n.abs() };
            if n != 1 || numer.is_empty() {
                numer.insert(0, n.to_string());
            }
        }
        if coeff_n < 0 && !neg {
            // The coefficient sign is usually already handled by split_sign.
            // Keep this branch for hand-built expressions.
            let prefix = if numer.is_empty() { "1" } else { "1" };
            let _ = prefix;
        }
    }

    let num_str = if numer.is_empty() {
        "1".to_string()
    } else {
        numer.join("\\,")
    };
    let mut out = if denom.is_empty() {
        num_str
    } else {
        format!("\\frac{{{}}}{{{}}}", num_str, denom.join("\\,"))
    };
    if neg {
        out = format!("-{}", out);
    } else if let Some(first) = items.first() {
        if let Expr::Num(n, _) = first {
            if *n < 0 && !out.starts_with('-') {
                out = format!("-{}", out);
            }
        }
    }
    out
}

fn latex_factor(e: &Expr) -> String {
    match e {
        Expr::Add(_) => format!("\\left({}\\right)", latex_expr(e)),
        Expr::Mul(_) => format!("\\left({}\\right)", latex_mul(e)),
        _ => latex_expr(e),
    }
}

fn latex_pow(base: &Expr, exp: &Expr) -> String {
    if let Some((n, d)) = exp.as_rational() {
        if n == -1 && d == 1 {
            return format!("\\frac{{1}}{{{}}}", wrap_latex(base));
        }
    }
    latex_pow_inner(base, exp)
}

fn latex_pow_inner(base: &Expr, exp: &Expr) -> String {
    if let Some((n, d)) = exp.as_rational() {
        if n == 1 && d == 2 {
            return format!("\\sqrt{{{}}}", latex_expr(base));
        }
        if n == -1 && d == 2 {
            return format!("\\frac{{1}}{{\\sqrt{{{}}}}}", latex_expr(base));
        }
        if n < 0 {
            let abs_exp = Expr::Num(if n == i128::MIN { n } else { -n }, d);
            return format!("\\frac{{1}}{{{}}}", latex_pow_inner(base, &abs_exp));
        }
    }
    let base_str = match base {
        Expr::Sym(_) | Expr::Num(_, _) | Expr::Call(_, _) => latex_expr(base),
        _ => format!("\\left({}\\right)", latex_expr(base)),
    };
    let exp_str = match exp {
        Expr::Num(n, d) => {
            if *d == 1 {
                n.to_string()
            } else {
                format!("\\frac{{{}}}{{{}}}", n, d)
            }
        }
        _ => latex_expr(exp),
    };
    format!("{}^{{{}}}", base_str, exp_str)
}

fn latex_call(name: &str, args: &[Expr]) -> String {
    let lname = name.to_ascii_lowercase();
    let arg_list =
        |sep: &str| -> String { args.iter().map(latex_expr).collect::<Vec<_>>().join(sep) };
    if lname == "factorial" && args.len() == 1 {
        let inner = match &args[0] {
            Expr::Sym(_) | Expr::Num(_, _) => latex_expr(&args[0]),
            _ => format!("\\left({}\\right)", latex_expr(&args[0])),
        };
        return format!("{}!", inner);
    }
    match lname.as_str() {
        "sin" | "cos" | "tan" | "cot" | "sec" | "csc" | "sinh" | "cosh" | "tanh" => {
            if args.len() == 1 {
                format!("\\{}\\left({}\\right)", lname, latex_expr(&args[0]))
            } else {
                format!(
                    "\\operatorname{{{}}}\\left({}\\right)",
                    lname,
                    arg_list(", ")
                )
            }
        }
        "asin" | "arcsin" => format!("\\arcsin\\left({}\\right)", arg_list(", ")),
        "acos" | "arccos" => format!("\\arccos\\left({}\\right)", arg_list(", ")),
        "atan" | "arctan" => format!("\\arctan\\left({}\\right)", arg_list(", ")),
        "log" | "ln" => {
            if args.len() == 1 {
                format!("\\ln\\left({}\\right)", latex_expr(&args[0]))
            } else if args.len() == 2 {
                format!(
                    "\\log_{{{}}}\\left({}\\right)",
                    latex_expr(&args[1]),
                    latex_expr(&args[0])
                )
            } else {
                format!("\\ln\\left({}\\right)", arg_list(", "))
            }
        }
        "exp" if args.len() == 1 => format!("e^{{{}}}", latex_expr(&args[0])),
        "sqrt" if args.len() == 1 => format!("\\sqrt{{{}}}", latex_expr(&args[0])),
        "abs" if args.len() == 1 => format!("\\left|{}\\right|", latex_expr(&args[0])),
        "floor" if args.len() == 1 => {
            format!("\\left\\lfloor {}\\right\\rfloor", latex_expr(&args[0]))
        }
        "ceiling" | "ceil" if args.len() == 1 => {
            format!("\\left\\lceil {}\\right\\rceil", latex_expr(&args[0]))
        }
        "max" | "min" => format!("\\{}\\left({}\\right)", lname, arg_list(", ")),
        "conj" | "conjugate" if args.len() == 1 => {
            format!("\\overline{{{}}}", latex_expr(&args[0]))
        }
        "re" | "real" if args.len() == 1 => {
            format!("\\operatorname{{Re}}\\left({}\\right)", latex_expr(&args[0]))
        }
        "im" | "imag" if args.len() == 1 => {
            format!("\\operatorname{{Im}}\\left({}\\right)", latex_expr(&args[0]))
        }
        "arg" | "carg" | "principal_arg" | "argument" if args.len() == 1 => {
            format!("\\operatorname{{Arg}}\\left({}\\right)", latex_expr(&args[0]))
        }
        "appell_f1" if args.len() == 6 => {
            format!(
                "F_{{1}}\\left({}; {}, {}; {}; {}, {}\\right)",
                latex_expr(&args[0]),
                latex_expr(&args[1]),
                latex_expr(&args[2]),
                latex_expr(&args[3]),
                latex_expr(&args[4]),
                latex_expr(&args[5])
            )
        }
        _ => format!(
            "\\operatorname{{{}}}\\left({}\\right)",
            escape_tex(name),
            arg_list(", ")
        ),
    }
}
