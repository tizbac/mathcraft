//! An evaluation session: variables, last result and built-in operations.

use std::collections::BTreeMap;

use crate::algebra::{
    coeff, degree, denominator, limit_expr, numerator, ratsimp, taylor, trigexpand, trigsimp,
};
use crate::ast::{Expr, eq, num, sym};
use crate::calculus::{differentiate, factor as factor_expr, integrate, solve, substitute_expr};
use crate::format::{latex, plain};
use crate::parser::parse_program;
use crate::simplify::{
    expand, floatify, simplify, simplify_add, simplify_call, simplify_mul, simplify_pow,
};

#[derive(Clone, Debug, PartialEq)]
pub struct EvalOutput {
    pub latex: String,
    pub text: String,
    pub kind: String,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct EvalResponse {
    pub outputs: Vec<EvalOutput>,
    pub error: Option<String>,
}

impl EvalResponse {
    pub fn ok(&self) -> bool {
        self.error.is_none()
    }
}

pub struct Engine {
    vars: BTreeMap<String, Expr>,
    functions: BTreeMap<String, (Vec<String>, Expr)>,
    last: Option<Expr>,
    call_depth: usize,
}

impl Default for Engine {
    fn default() -> Self {
        Self::new()
    }
}

impl Engine {
    pub fn new() -> Self {
        Engine {
            vars: BTreeMap::new(),
            functions: BTreeMap::new(),
            last: None,
            call_depth: 0,
        }
    }

    pub fn reset(&mut self) {
        self.vars.clear();
        self.functions.clear();
        self.last = None;
        self.call_depth = 0;
    }

    pub fn functions(&self) -> &BTreeMap<String, (Vec<String>, Expr)> {
        &self.functions
    }

    pub fn variables(&self) -> &BTreeMap<String, Expr> {
        &self.vars
    }

    pub fn evaluate(&mut self, input: &str) -> EvalResponse {
        let statements = match parse_program(input) {
            Ok(s) => s,
            Err(error) => {
                return EvalResponse {
                    outputs: Vec::new(),
                    error: Some(error),
                };
            }
        };
        let mut outputs = Vec::new();
        for statement in statements {
            match self.eval_expr(&statement.expr) {
                Ok(value) => {
                    self.last = Some(value.clone());
                    if !statement.suppress {
                        let is_status = matches!(&value, Expr::Sym(s) if s == "done");
                        outputs.push(EvalOutput {
                            latex: latex(&value),
                            text: plain(&value),
                            kind: if is_status {
                                "status".to_string()
                            } else {
                                "result".to_string()
                            },
                        });
                    }
                }
                Err(error) => {
                    return EvalResponse {
                        outputs,
                        error: Some(error),
                    };
                }
            }
        }
        EvalResponse {
            outputs,
            error: None,
        }
    }

    fn eval_expr(&mut self, e: &Expr) -> Result<Expr, String> {
        match e {
            Expr::Num(_, _) | Expr::Float(_) => Ok(e.clone()),
            Expr::Sym(name) => {
                if name == "%" {
                    Ok(self.last.clone().unwrap_or_else(|| sym("%")))
                } else if let Some(value) = self.vars.get(name) {
                    Ok(value.clone())
                } else {
                    Ok(e.clone())
                }
            }
            Expr::Assign(name, rhs) => {
                let value = self.eval_expr(rhs)?;
                self.vars.insert(name.clone(), value.clone());
                Ok(value)
            }
            Expr::FuncDef(name, params, body) => {
                let body = simplify(body);
                self.functions
                    .insert(name.clone(), (params.clone(), body.clone()));
                Ok(Expr::FuncDef(name.clone(), params.clone(), Box::new(body)))
            }
            Expr::Add(items) => {
                let mut values = Vec::with_capacity(items.len());
                for item in items {
                    values.push(self.eval_expr(item)?);
                }
                if values.iter().any(|v| matches!(v, Expr::Matrix(_))) {
                    let mut iterator = values.into_iter();
                    let first = iterator.next().unwrap_or_else(|| num(0));
                    let mut acc = match first {
                        Expr::Matrix(rows) => rows,
                        _ => return Err("add: cannot add a matrix and a scalar".to_string()),
                    };
                    for value in iterator {
                        match value {
                            Expr::Matrix(rows) => acc = matrix_add(&acc, &rows)?,
                            _ => return Err("add: cannot add a matrix and a scalar".to_string()),
                        }
                    }
                    if acc
                        .iter()
                        .map(|r| r.iter().map(Expr::clone).collect())
                        .collect::<Vec<Vec<Expr>>>()
                        .is_empty()
                    {
                        return Ok(Expr::Matrix(acc));
                    }
                    Ok(Expr::Matrix(acc))
                } else {
                    Ok(simplify_add(values))
                }
            }
            Expr::Mul(items) => {
                let mut values = Vec::with_capacity(items.len());
                for item in items {
                    values.push(self.eval_expr(item)?);
                }
                if values.iter().any(|v| matches!(v, Expr::Matrix(_))) {
                    eval_matrix_product(values)
                } else {
                    Ok(simplify_mul(values))
                }
            }
            Expr::Dot(a, b) => {
                let a = self.eval_expr(a)?;
                let b = self.eval_expr(b)?;
                match (&a, &b) {
                    (Expr::Matrix(ra), Expr::Matrix(rb)) => Ok(Expr::Matrix(matrix_mul(ra, rb)?)),
                    (Expr::Matrix(rows), Expr::List(col)) => {
                        let width = rows.first().map(|r| r.len()).unwrap_or(0);
                        if col.len() != width {
                            return Err("dot: matrix and list dimensions do not match".to_string());
                        }
                        let mut out = Vec::new();
                        for row in rows {
                            let terms: Vec<Expr> = row
                                .iter()
                                .zip(col.iter())
                                .map(|(x, y)| simplify_mul(vec![x.clone(), y.clone()]))
                                .collect();
                            out.push(simplify_add(terms));
                        }
                        Ok(Expr::List(out))
                    }
                    (Expr::List(row), Expr::Matrix(rows)) => {
                        let width = rows.first().map(|r| r.len()).unwrap_or(0);
                        if row.len() != rows.len() {
                            return Err("dot: list and matrix dimensions do not match".to_string());
                        }
                        let mut out = Vec::new();
                        for c in 0..width {
                            let terms: Vec<Expr> = row
                                .iter()
                                .zip(rows.iter())
                                .map(|(x, r)| simplify_mul(vec![x.clone(), r[c].clone()]))
                                .collect();
                            out.push(simplify_add(terms));
                        }
                        Ok(Expr::Matrix(vec![out]))
                    }
                    (Expr::List(a), Expr::List(b)) => {
                        if a.len() != b.len() {
                            return Err("dot: list lengths do not match".to_string());
                        }
                        let terms: Vec<Expr> = a
                            .iter()
                            .zip(b.iter())
                            .map(|(x, y)| simplify_mul(vec![x.clone(), y.clone()]))
                            .collect();
                        Ok(simplify_add(terms))
                    }
                    (Expr::Matrix(rows), other) => {
                        let scaled = scale_rows(rows.clone(), vec![other.clone()]);
                        Ok(Expr::Matrix(scaled))
                    }
                    (other, Expr::Matrix(rows)) => {
                        let scaled = scale_rows(rows.clone(), vec![other.clone()]);
                        Ok(Expr::Matrix(scaled))
                    }
                    _ => Ok(Expr::Dot(Box::new(a), Box::new(b))),
                }
            }
            Expr::Pow(base, exp) => {
                let base = self.eval_expr(base)?;
                let exp = self.eval_expr(exp)?;
                if let Expr::Matrix(rows) = &base {
                    if let Some(n) = exp.as_int() {
                        if n == 0 {
                            return Ok(Expr::Matrix(identity_rows(rows.len())));
                        }
                        if n < 0 && n == -1 {
                            return Ok(Expr::Matrix(matrix_inverse(rows)?));
                        }
                        if n > 0 && n <= 16 {
                            let mut acc = identity_rows(rows.len());
                            for _ in 0..n {
                                acc = matrix_mul(&acc, rows)?;
                            }
                            return Ok(Expr::Matrix(acc));
                        }
                    }
                    return Err("matrix power: use -1 or a small non-negative integer".to_string());
                }
                Ok(simplify_pow(base, exp))
            }
            Expr::Call(name, args) => self.eval_call(name, args),
            Expr::List(items) => {
                let mut out = Vec::with_capacity(items.len());
                for item in items {
                    out.push(self.eval_expr(item)?);
                }
                Ok(Expr::List(out))
            }
            Expr::Matrix(rows) => {
                let mut out = Vec::with_capacity(rows.len());
                for row in rows {
                    let mut new_row = Vec::with_capacity(row.len());
                    for cell in row {
                        new_row.push(self.eval_expr(cell)?);
                    }
                    out.push(new_row);
                }
                Ok(Expr::Matrix(out))
            }
            Expr::Eq(a, b) => {
                let a = self.eval_expr(a)?;
                let b = self.eval_expr(b)?;
                Ok(eq(simplify(&a), simplify(&b)))
            }
        }
    }

    fn eval_call(&mut self, name: &str, args: &[Expr]) -> Result<Expr, String> {
        let lname = name.to_ascii_lowercase();
        match lname.as_str() {
            "diff" => {
                if args.len() != 2 && args.len() != 3 {
                    return Err(format!(
                        "diff: expected 2 or 3 arguments, got {}",
                        args.len()
                    ));
                }
                let mut result = self.eval_expr(&args[0])?;
                let var = match &args[1] {
                    Expr::Sym(s) => s.clone(),
                    _ => return Err("diff: second argument must be a variable".to_string()),
                };
                let times = if args.len() == 3 {
                    let n = self.eval_expr(&args[2])?;
                    match n.as_int() {
                        Some(k) if k >= 0 && k <= 16 => k,
                        _ => {
                            return Err(
                                "diff: derivative order must be a small non-negative integer"
                                    .to_string(),
                            );
                        }
                    }
                } else {
                    1
                };
                for _ in 0..times {
                    result = differentiate(&result, &var)?;
                }
                Ok(result)
            }
            "integrate" => {
                if args.len() != 2 && args.len() != 4 {
                    return Err(format!(
                        "integrate: expected 2 or 4 arguments, got {}",
                        args.len()
                    ));
                }
                let expr = self.eval_expr(&args[0])?;
                let var = match &args[1] {
                    Expr::Sym(s) => s.clone(),
                    _ => return Err("integrate: second argument must be a variable".to_string()),
                };
                let antiderivative = integrate(&expr, &var)?;
                if args.len() == 4 {
                    let lower = self.eval_expr(&args[2])?;
                    let upper = self.eval_expr(&args[3])?;
                    let var_expr = sym(&var);
                    let upper_value =
                        simplify(&substitute_expr(&antiderivative, &var_expr, &upper));
                    let lower_value =
                        simplify(&substitute_expr(&antiderivative, &var_expr, &lower));
                    let result =
                        simplify_add(vec![upper_value, simplify_mul(vec![num(-1), lower_value])]);
                    Ok(result)
                } else {
                    Ok(antiderivative)
                }
            }
            "solve" => {
                if args.len() != 2 {
                    return Err(format!("solve: expected 2 arguments, got {}", args.len()));
                }
                let expr = self.eval_expr(&args[0])?;
                let var = match &args[1] {
                    Expr::Sym(s) => s.clone(),
                    _ => return Err("solve: second argument must be a variable".to_string()),
                };
                solve(&expr, &var)
            }
            "subst" => {
                if args.len() == 2 {
                    let (lhs, rhs) = match &args[0] {
                        Expr::Eq(a, b) => (&**a, &**b),
                        _ => {
                            return Err(
                                "subst: two-argument form expects an equation such as x = 2"
                                    .to_string(),
                            );
                        }
                    };
                    let target = match lhs {
                        Expr::Sym(s) => sym(s),
                        other => self.eval_expr(other)?,
                    };
                    let replacement = self.eval_expr(rhs)?;
                    let expr = self.eval_expr(&args[1])?;
                    Ok(simplify(&substitute_expr(&expr, &target, &replacement)))
                } else if args.len() == 3 {
                    let replacement = self.eval_expr(&args[0])?;
                    let target = match &args[1] {
                        Expr::Sym(s) => sym(s),
                        other => self.eval_expr(other)?,
                    };
                    let expr = self.eval_expr(&args[2])?;
                    Ok(simplify(&substitute_expr(&expr, &target, &replacement)))
                } else {
                    return Err(format!(
                        "subst: expected 2 or 3 arguments, got {}",
                        args.len()
                    ));
                }
            }
            "expand" | "multthru" | "distrib" => {
                let expr = one_arg(&lname, args)?;
                let value = self.eval_expr(&expr)?;
                Ok(expand(&value))
            }
            "factor" => {
                let expr = one_arg(&lname, args)?;
                let value = self.eval_expr(&expr)?;
                factor_expr(&value)
            }
            "simplify" => {
                let expr = one_arg(&lname, args)?;
                let value = self.eval_expr(&expr)?;
                Ok(simplify(&value))
            }
            "ratsimp" | "fullratsimp" | "radcan" | "together" => {
                let expr = one_arg(&lname, args)?;
                let value = self.eval_expr(&expr)?;
                Ok(ratsimp(&value))
            }
            "trigsimp" => {
                let expr = one_arg(&lname, args)?;
                let value = self.eval_expr(&expr)?;
                Ok(trigsimp(&value))
            }
            "trigexpand" => {
                let expr = one_arg(&lname, args)?;
                let value = self.eval_expr(&expr)?;
                Ok(trigexpand(&value))
            }
            "num" | "numerator" => {
                let value = self.eval_expr(&one_arg(&lname, args)?)?;
                Ok(numerator(&value))
            }
            "denom" | "denominator" => {
                let value = self.eval_expr(&one_arg(&lname, args)?)?;
                Ok(denominator(&value))
            }
            "limit" => {
                if args.len() != 3 {
                    return Err(format!("limit: expected 3 arguments, got {}", args.len()));
                }
                let expr = self.eval_expr(&args[0])?;
                let var = match &args[1] {
                    Expr::Sym(s) => s.clone(),
                    _ => return Err("limit: second argument must be a variable".to_string()),
                };
                let point = self.eval_expr(&args[2])?;
                limit_expr(&expr, &var, &point)
            }
            "taylor" => {
                if args.len() != 4 {
                    return Err(format!("taylor: expected 4 arguments, got {}", args.len()));
                }
                let expr = self.eval_expr(&args[0])?;
                let var = match &args[1] {
                    Expr::Sym(s) => s.clone(),
                    _ => return Err("taylor: second argument must be a variable".to_string()),
                };
                let point = self.eval_expr(&args[2])?;
                let order = self.eval_expr(&args[3])?;
                let n = order
                    .as_int()
                    .ok_or_else(|| "taylor: order must be an integer".to_string())?;
                taylor(&expr, &var, &point, n)
            }
            "coeff" => {
                if args.len() != 3 {
                    return Err(format!("coeff: expected 3 arguments, got {}", args.len()));
                }
                let expr = self.eval_expr(&args[0])?;
                let var = match &args[1] {
                    Expr::Sym(s) => s.clone(),
                    _ => return Err("coeff: second argument must be a variable".to_string()),
                };
                let n_expr = self.eval_expr(&args[2])?;
                let n = n_expr
                    .as_int()
                    .ok_or_else(|| "coeff: third argument must be an integer".to_string())?;
                coeff(&expr, &var, n)
            }
            "degree" | "hipow" => {
                if args.len() != 2 {
                    return Err(format!("degree: expected 2 arguments, got {}", args.len()));
                }
                let expr = self.eval_expr(&args[0])?;
                let var = match &args[1] {
                    Expr::Sym(s) => s.clone(),
                    _ => return Err("degree: second argument must be a variable".to_string()),
                };
                Ok(num(degree(&expr, &var)?))
            }
            "sum" | "product" => {
                if args.len() != 4 {
                    return Err(format!(
                        "{}: expected 4 arguments, got {}",
                        lname,
                        args.len()
                    ));
                }
                let var = match &args[1] {
                    Expr::Sym(s) => s.clone(),
                    _ => return Err(format!("{}: second argument must be a variable", lname)),
                };
                let lower = self.eval_expr(&args[2])?;
                let upper = self.eval_expr(&args[3])?;
                let a = lower
                    .as_int()
                    .ok_or_else(|| format!("{}: lower bound must be an integer", lname))?;
                let b = upper
                    .as_int()
                    .ok_or_else(|| format!("{}: upper bound must be an integer", lname))?;
                if b - a > 100_000 {
                    return Err(format!("{}: range is too large", lname));
                }
                let body = self.eval_expr(&args[0])?;
                let var_expr = sym(&var);
                let mut acc = if lname == "sum" { num(0) } else { num(1) };
                if a <= b {
                    for k in a..=b {
                        let term = simplify(&substitute_expr(&body, &var_expr, &num(k)));
                        if lname == "sum" {
                            acc = simplify_add(vec![acc, term]);
                        } else {
                            acc = simplify_mul(vec![acc, term]);
                        }
                    }
                }
                Ok(acc)
            }
            "makelist" => {
                if args.len() != 4 {
                    return Err(format!(
                        "makelist: expected 4 arguments, got {}",
                        args.len()
                    ));
                }
                let var = match &args[1] {
                    Expr::Sym(s) => s.clone(),
                    _ => return Err("makelist: second argument must be a variable".to_string()),
                };
                let lower = self.eval_expr(&args[2])?;
                let upper = self.eval_expr(&args[3])?;
                let a = lower
                    .as_int()
                    .ok_or_else(|| "makelist: lower bound must be an integer".to_string())?;
                let b = upper
                    .as_int()
                    .ok_or_else(|| "makelist: upper bound must be an integer".to_string())?;
                if b - a > 100_000 {
                    return Err("makelist: range is too large".to_string());
                }
                let mut out = Vec::new();
                let var_expr = sym(&var);
                if a <= b {
                    for k in a..=b {
                        let term = substitute_expr(&args[0], &var_expr, &num(k));
                        out.push(self.eval_expr(&term)?);
                    }
                }
                Ok(Expr::List(out))
            }
            "length" => {
                let value = self.eval_expr(&one_arg(&lname, args)?)?;
                match value {
                    Expr::List(items) => Ok(num(items.len() as i128)),
                    Expr::Matrix(rows) => Ok(num(rows.len() as i128)),
                    _ => Err("length: argument must be a list or matrix".to_string()),
                }
            }
            "first" | "last" | "rest" | "reverse" => {
                let value = self.eval_expr(&one_arg(&lname, args)?)?;
                match value {
                    Expr::List(items) => match lname.as_str() {
                        "first" => items
                            .first()
                            .cloned()
                            .ok_or_else(|| "first: empty list".to_string()),
                        "last" => items
                            .last()
                            .cloned()
                            .ok_or_else(|| "last: empty list".to_string()),
                        "rest" => Ok(Expr::List(items.into_iter().skip(1).collect())),
                        "reverse" => {
                            let mut reversed = items;
                            reversed.reverse();
                            Ok(Expr::List(reversed))
                        }
                        _ => unreachable!(),
                    },
                    _ => Err(format!("{}: argument must be a list", lname)),
                }
            }
            "append" => {
                let mut out = Vec::new();
                for arg in args {
                    match self.eval_expr(arg)? {
                        Expr::List(items) => out.extend(items),
                        _ => return Err("append: arguments must be lists".to_string()),
                    }
                }
                Ok(Expr::List(out))
            }
            "part" => {
                if args.len() != 2 {
                    return Err(format!("part: expected 2 arguments, got {}", args.len()));
                }
                let list = self.eval_expr(&args[0])?;
                let idx = self.eval_expr(&args[1])?;
                let i = idx
                    .as_int()
                    .ok_or_else(|| "part: index must be an integer".to_string())?;
                match list {
                    Expr::List(items) => {
                        if i >= 1 && (i as usize) <= items.len() {
                            Ok(items[(i - 1) as usize].clone())
                        } else {
                            Err(format!("part: index {} out of range", i))
                        }
                    }
                    Expr::Matrix(rows) => {
                        if i >= 1 && (i as usize) <= rows.len() {
                            Ok(Expr::List(rows[(i - 1) as usize].clone()))
                        } else {
                            Err(format!("part: row {} out of range", i))
                        }
                    }
                    _ => Err("part: argument must be a list or matrix".to_string()),
                }
            }
            "gcd" | "lcm" => {
                let mut value: i128 = 0;
                let mut first = true;
                for arg in args {
                    let v = self.eval_expr(arg)?;
                    let n = v
                        .as_int()
                        .ok_or_else(|| format!("{}: arguments must be integers", lname))?
                        .abs();
                    if first {
                        value = n;
                        first = false;
                    } else if lname == "gcd" {
                        value = gcd_i128(value, n);
                    } else if value == 0 || n == 0 {
                        value = 0;
                    } else {
                        value = (value / gcd_i128(value, n)).saturating_mul(n);
                    }
                }
                Ok(num(value))
            }
            "mod" => {
                if args.len() != 2 {
                    return Err(format!("mod: expected 2 arguments, got {}", args.len()));
                }
                let a = self.eval_expr(&args[0])?;
                let b = self.eval_expr(&args[1])?;
                if let (Some(x), Some(m)) = (a.as_int(), b.as_int()) {
                    if m == 0 {
                        return Err("mod: division by zero".to_string());
                    }
                    return Ok(num(x.rem_euclid(m)));
                }
                if let (Some(x), Some(m)) = (a.as_float(), b.as_float()) {
                    if m == 0.0 {
                        return Err("mod: division by zero".to_string());
                    }
                    let r = ((x % m) + m) % m;
                    return Ok(Expr::Float(r));
                }
                Err("mod: arguments must be numbers".to_string())
            }
            "float" | "numer" | "bfloat" => {
                let expr = one_arg(&lname, args)?;
                let value = self.eval_expr(&expr)?;
                Ok(floatify(&value))
            }
            "matrix" => {
                let mut rows = Vec::new();
                for arg in args {
                    let value = self.eval_expr(arg)?;
                    match value {
                        Expr::List(items) => {
                            let mut row = Vec::new();
                            for item in items {
                                row.push(item);
                            }
                            rows.push(row);
                        }
                        Expr::Matrix(inner) => rows.extend(inner),
                        _ => {
                            return Err(
                                "matrix: each argument must be a row list [a, b, ...]".to_string()
                            );
                        }
                    }
                }
                if rows.is_empty() {
                    return Err("matrix: expected at least one row".to_string());
                }
                let width = rows[0].len();
                if rows.iter().any(|r| r.len() != width) {
                    return Err("matrix: all rows must have the same number of columns".to_string());
                }
                Ok(Expr::Matrix(rows))
            }
            "determinant" | "det" => {
                let value = self.eval_expr(&one_arg(&lname, args)?)?;
                match value {
                    Expr::Matrix(rows) => matrix_determinant(&rows),
                    _ => Err("determinant: argument must be a matrix".to_string()),
                }
            }
            "transpose" | "transpose_matrix" => {
                let value = self.eval_expr(&one_arg(&lname, args)?)?;
                match value {
                    Expr::Matrix(rows) => {
                        let width = rows.first().map(|r| r.len()).unwrap_or(0);
                        let mut out = Vec::new();
                        for c in 0..width {
                            let mut row = Vec::new();
                            for r in &rows {
                                row.push(r.get(c).cloned().unwrap_or_else(|| num(0)));
                            }
                            out.push(row);
                        }
                        Ok(Expr::Matrix(out))
                    }
                    _ => Err("transpose: argument must be a matrix".to_string()),
                }
            }
            "inverse" | "invert" => {
                let value = self.eval_expr(&one_arg(&lname, args)?)?;
                match value {
                    Expr::Matrix(rows) => Ok(Expr::Matrix(matrix_inverse(&rows)?)),
                    _ => Err("inverse: argument must be a matrix".to_string()),
                }
            }
            "lhs" | "rhs" => {
                let value = self.eval_expr(&one_arg(&lname, args)?)?;
                match value {
                    Expr::Eq(a, b) => {
                        if lname == "lhs" {
                            Ok(*a)
                        } else {
                            Ok(*b)
                        }
                    }
                    _ => Err(format!("{}: argument must be an equation", lname)),
                }
            }
            "kill" | "reset" => {
                if args.is_empty()
                    || (args.len() == 1 && matches!(&args[0], Expr::Sym(s) if s == "all"))
                {
                    self.vars.clear();
                    self.functions.clear();
                    self.last = None;
                    return Ok(sym("done"));
                }
                let mut names = Vec::new();
                for arg in args {
                    match arg {
                        Expr::Sym(s) => names.push(s.clone()),
                        Expr::List(items) => {
                            for item in items {
                                match item {
                                    Expr::Sym(s) => names.push(s.clone()),
                                    _ => {
                                        return Err(
                                            "kill: expected variable names or `all`".to_string()
                                        );
                                    }
                                }
                            }
                        }
                        _ => return Err("kill: expected variable names or `all`".to_string()),
                    }
                }
                for name in names {
                    if name == "all" {
                        self.vars.clear();
                        self.functions.clear();
                        self.last = None;
                    } else {
                        self.vars.remove(&name);
                        self.functions.remove(&name);
                    }
                }
                Ok(sym("done"))
            }
            "ev" | "at" => {
                if args.is_empty() {
                    return Err("ev: expected an expression".to_string());
                }
                let mut value = self.eval_expr(&args[0])?;
                for assignment in &args[1..] {
                    if let Expr::Eq(lhs, rhs) = assignment {
                        let target = match &**lhs {
                            Expr::Sym(s) => sym(s),
                            other => self.eval_expr(other)?,
                        };
                        let replacement = self.eval_expr(rhs)?;
                        value = simplify(&substitute_expr(&value, &target, &replacement));
                    }
                }
                Ok(value)
            }
            _ => {
                if let Some((params, body)) = self.functions.get(name).cloned() {
                    if params.len() != args.len() {
                        return Err(format!(
                            "{}: expected {} arguments, got {}",
                            name,
                            params.len(),
                            args.len()
                        ));
                    }
                    let mut values = Vec::with_capacity(args.len());
                    for arg in args {
                        values.push(self.eval_expr(arg)?);
                    }
                    let mut expanded = body;
                    for (param, value) in params.iter().zip(values.into_iter()) {
                        expanded = substitute_expr(&expanded, &sym(param), &value);
                    }
                    if self.call_depth > 64 {
                        return Err(format!("{}: recursion limit exceeded", name));
                    }
                    self.call_depth += 1;
                    let result = self.eval_expr(&expanded);
                    self.call_depth -= 1;
                    return result;
                }
                let mut values = Vec::with_capacity(args.len());
                for arg in args {
                    values.push(self.eval_expr(arg)?);
                }
                Ok(simplify_call(name, values))
            }
        }
    }
}

fn gcd_i128(mut a: i128, mut b: i128) -> i128 {
    a = a.abs();
    b = b.abs();
    while b != 0 {
        let r = a % b;
        a = b;
        b = r;
    }
    a
}

fn one_arg(name: &str, args: &[Expr]) -> Result<Expr, String> {
    if args.len() == 1 {
        Ok(args[0].clone())
    } else {
        Err(format!("{}: expected 1 argument, got {}", name, args.len()))
    }
}

// ---------------------------------------------------------------------------
// Matrix helpers

fn matrix_add(a: &[Vec<Expr>], b: &[Vec<Expr>]) -> Result<Vec<Vec<Expr>>, String> {
    if a.len() != b.len() || a.first().map(|r| r.len()) != b.first().map(|r| r.len()) {
        return Err("add: matrix dimensions do not match".to_string());
    }
    let mut out = Vec::with_capacity(a.len());
    for (ra, rb) in a.iter().zip(b.iter()) {
        let mut row = Vec::with_capacity(ra.len());
        for (x, y) in ra.iter().zip(rb.iter()) {
            row.push(simplify_add(vec![x.clone(), y.clone()]));
        }
        out.push(row);
    }
    Ok(out)
}

fn scale_rows(rows: Vec<Vec<Expr>>, factors: Vec<Expr>) -> Vec<Vec<Expr>> {
    rows.into_iter()
        .map(|row| {
            row.into_iter()
                .map(|cell| {
                    let mut items = factors.clone();
                    items.push(cell);
                    simplify_mul(items)
                })
                .collect()
        })
        .collect()
}

fn matrix_mul(a: &[Vec<Expr>], b: &[Vec<Expr>]) -> Result<Vec<Vec<Expr>>, String> {
    let rows = a.len();
    let inner = a.first().map(|r| r.len()).unwrap_or(0);
    let cols = b.first().map(|r| r.len()).unwrap_or(0);
    if b.len() != inner {
        return Err(format!(
            "matrix product: cannot multiply {}x{} by {}x{}",
            rows,
            inner,
            b.len(),
            cols
        ));
    }
    let mut out = Vec::with_capacity(rows);
    for i in 0..rows {
        let mut row = Vec::with_capacity(cols);
        for j in 0..cols {
            let mut terms = Vec::with_capacity(inner);
            for k in 0..inner {
                terms.push(simplify_mul(vec![a[i][k].clone(), b[k][j].clone()]));
            }
            row.push(simplify_add(terms));
        }
        out.push(row);
    }
    Ok(out)
}

fn eval_matrix_product(values: Vec<Expr>) -> Result<Expr, String> {
    let mut scalar_factors: Vec<Expr> = Vec::new();
    let mut matrices: Vec<Vec<Vec<Expr>>> = Vec::new();
    for value in values {
        match value {
            Expr::Matrix(rows) => matrices.push(rows),
            other => scalar_factors.push(other),
        }
    }
    if matrices.is_empty() {
        return Ok(simplify_mul(scalar_factors));
    }
    let first = &matrices[0];
    let rows = first.len();
    let cols = first.first().map(|r| r.len()).unwrap_or(0);
    let mut result = first.clone();
    for matrix in matrices.iter().skip(1) {
        if matrix.len() != rows || matrix.first().map(|r| r.len()).unwrap_or(0) != cols {
            return Err("multiply: matrix dimensions do not match".to_string());
        }
        for (r, row) in result.iter_mut().enumerate() {
            for (c, cell) in row.iter_mut().enumerate() {
                *cell = simplify_mul(vec![cell.clone(), matrix[r][c].clone()]);
            }
        }
    }
    if !scalar_factors.is_empty() {
        result = scale_rows(result, scalar_factors);
    }
    Ok(Expr::Matrix(result))
}

fn identity_rows(n: usize) -> Vec<Vec<Expr>> {
    let mut rows = Vec::with_capacity(n);
    for i in 0..n {
        let mut row = Vec::with_capacity(n);
        for j in 0..n {
            row.push(if i == j { num(1) } else { num(0) });
        }
        rows.push(row);
    }
    rows
}

fn matrix_determinant(rows: &[Vec<Expr>]) -> Result<Expr, String> {
    let n = rows.len();
    if n == 0 || rows.iter().any(|r| r.len() != n) {
        return Err("determinant: expected a square matrix".to_string());
    }
    if n == 1 {
        return Ok(rows[0][0].clone());
    }
    if n == 2 {
        let ad = simplify_mul(vec![rows[0][0].clone(), rows[1][1].clone()]);
        let bc = simplify_mul(vec![rows[0][1].clone(), rows[1][0].clone()]);
        return Ok(simplify_add(vec![ad, simplify_mul(vec![num(-1), bc])]));
    }
    let mut terms = Vec::new();
    for col in 0..n {
        let mut minor = Vec::with_capacity(n - 1);
        for r in 1..n {
            let mut new_row = Vec::with_capacity(n - 1);
            for c in 0..n {
                if c != col {
                    new_row.push(rows[r][c].clone());
                }
            }
            minor.push(new_row);
        }
        let minor_det = matrix_determinant(&minor)?;
        let term = simplify_mul(vec![rows[0][col].clone(), minor_det]);
        if col % 2 == 1 {
            terms.push(simplify_mul(vec![num(-1), term]));
        } else {
            terms.push(term);
        }
    }
    Ok(simplify_add(terms))
}

fn matrix_inverse(rows: &[Vec<Expr>]) -> Result<Vec<Vec<Expr>>, String> {
    let n = rows.len();
    if n == 0 || rows.iter().any(|r| r.len() != n) {
        return Err("inverse: expected a square matrix".to_string());
    }
    let mut aug: Vec<Vec<Expr>> = Vec::with_capacity(n);
    let identity = identity_rows(n);
    for i in 0..n {
        let mut row = rows[i].clone();
        row.extend(identity[i].iter().cloned());
        aug.push(row);
    }
    for col in 0..n {
        let pivot = (col..n).find(|&r| !aug[r][col].is_zero());
        let Some(pivot) = pivot else {
            return Err("inverse: matrix is singular".to_string());
        };
        if pivot != col {
            aug.swap(col, pivot);
        }
        let pivot_value = aug[col][col].clone();
        if !pivot_value.is_one() {
            for cell in aug[col].iter_mut() {
                *cell = simplify_mul(vec![
                    cell.clone(),
                    simplify_pow(pivot_value.clone(), num(-1)),
                ]);
            }
        }
        let pivot_row = aug[col].clone();
        for r in 0..n {
            if r == col {
                continue;
            }
            let factor = aug[r][col].clone();
            if factor.is_zero() {
                continue;
            }
            for c in 0..2 * n {
                let subtract = simplify_mul(vec![factor.clone(), pivot_row[c].clone()]);
                aug[r][c] = simplify_add(vec![
                    aug[r][c].clone(),
                    simplify_mul(vec![num(-1), subtract]),
                ]);
            }
        }
    }
    Ok(aug.into_iter().map(|row| row[n..].to_vec()).collect())
}
