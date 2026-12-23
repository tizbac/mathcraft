//! An evaluation session: variables, last result and built-in operations.

use std::collections::BTreeMap;

use crate::algebra::{
    coeff, degree, denominator, limit_expr, numerator, ratsimp, taylor, trigexpand, trigsimp,
};
use crate::ast::{Expr, eq, num, sym};
use crate::calculus::{
    differentiate, factor as factor_expr, integrate, solve, solve_system, substitute_expr,
};
use crate::format::{latex, plain};
use crate::parser::parse_program;
use crate::plot::{
    self, Curve2D, Curve3D, Plot2DData, Plot3DData, PlotPoint2D, PlotSpec,
};
use crate::simplify::{
    expand, floatify, numeric_eval, simplify, simplify_add, simplify_call, simplify_mul,
    simplify_pow,
};

#[derive(Clone, Debug, PartialEq)]
pub struct EvalOutput {
    pub latex: String,
    pub text: String,
    pub kind: String,
    pub plot: Option<PlotSpec>,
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
    pending_plot: Option<PlotSpec>,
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
            pending_plot: None,
        }
    }

    pub fn reset(&mut self) {
        self.vars.clear();
        self.functions.clear();
        self.last = None;
        self.call_depth = 0;
        self.pending_plot = None;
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
                    if let Some(plot_spec) = self.pending_plot.take() {
                        self.last = Some(value.clone());
                        if !statement.suppress {
                            let (kind, text) = match &plot_spec {
                                PlotSpec::Plot2D(data) => (
                                    "plot2d",
                                    format!("[2D plot: {}]", data.title),
                                ),
                                PlotSpec::Plot3D(data) => (
                                    "plot3d",
                                    format!("[3D plot: {}]", data.title),
                                ),
                            };
                            outputs.push(EvalOutput {
                                latex: String::new(),
                                text,
                                kind: kind.to_string(),
                                plot: Some(plot_spec),
                            });
                        }
                        continue;
                    }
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
                            plot: None,
                        });
                    }
                }
                Err(error) => {
                    self.pending_plot = None;
                    return EvalResponse {
                        outputs,
                        error: Some(error),
                    };
                }
            }
        }
        EvalResponse {
            outputs: merge_same_dimension_plots(outputs),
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

    fn numeric_bound(&mut self, expr: &Expr) -> Result<f64, String> {
        let value = self.eval_expr(expr)?;
        numeric_eval(&value)
            .filter(|v| v.is_finite())
            .ok_or_else(|| format!("plot: expected a finite numeric bound, got {}", plain(&value)))
    }

    fn parse_range_node(&mut self, node: &Expr) -> Result<(String, f64, f64), String> {
        match node {
            Expr::List(items) if items.len() == 3 => {
                let var = match &items[0] {
                    Expr::Sym(s) => s.clone(),
                    _ => return Err("plot: range must look like [x, min, max]".to_string()),
                };
                let a = self.numeric_bound(&items[1])?;
                let b = self.numeric_bound(&items[2])?;
                if a == b {
                    return Err("plot: range minimum and maximum must differ".to_string());
                }
                Ok((var, a, b))
            }
            _ => Err("plot: expected a range [variable, min, max]".to_string()),
        }
    }

    fn parse_plot_range_at(
        &mut self,
        args: &[Expr],
        at: usize,
    ) -> Result<((String, f64, f64), usize), String> {
        if at >= args.len() {
            return Err("plot: missing plotting range".to_string());
        }
        if let Expr::List(items) = &args[at] {
            if items.len() == 3 {
                return Ok((self.parse_range_node(&args[at])?, at + 1));
            }
        }
        if at + 2 < args.len() {
            if let Expr::Sym(var) = &args[at] {
                let a = self.numeric_bound(&args[at + 1])?;
                let b = self.numeric_bound(&args[at + 2])?;
                if a == b {
                    return Err("plot: range minimum and maximum must differ".to_string());
                }
                return Ok(((var.clone(), a, b), at + 3));
            }
        }
        Err("plot: expected a range [variable, min, max]".to_string())
    }

    fn plot_function_list(&self, input: &Expr) -> Result<Vec<Expr>, String> {
        match input {
            Expr::List(items) => {
                if items.is_empty() {
                    Err("plot: function list is empty".to_string())
                } else {
                    Ok(items.clone())
                }
            }
            other => Ok(vec![other.clone()]),
        }
    }

    fn plot_field(&mut self, input: &Expr) -> Result<(Expr, String, bool), String> {
        let evaluated = self.eval_expr(input)?;
        let label = plain(&evaluated);
        let is_equation = matches!(&evaluated, Expr::Eq(_, _));
        let field = match evaluated {
            Expr::Eq(a, b) => simplify_add(vec![
                *a,
                simplify_mul(vec![num(-1), *b]),
            ]),
            other => other,
        };
        Ok((field, label, is_equation))
    }

    fn finalize_plot_2d(&mut self, mut data: Plot2DData) -> Result<Expr, String> {
        if data.x_min > data.x_max {
            std::mem::swap(&mut data.x_min, &mut data.x_max);
        }
        if let Some((lo, hi)) = plot::auto_bounds_x(&data) {
            if data.x_min == data.x_max {
                data.x_min = lo;
                data.x_max = hi;
            }
        }
        if let Some((lo, hi)) = plot::auto_bounds_y(&data) {
            if data.y_min == data.y_max {
                data.y_min = lo;
                data.y_max = hi;
            }
        }
        if data.y_min == data.y_max {
            data.y_min -= 1.0;
            data.y_max += 1.0;
        }
        if data.x_min == data.x_max {
            data.x_min -= 1.0;
            data.x_max += 1.0;
        }
        self.pending_plot = Some(PlotSpec::Plot2D(data));
        Ok(sym("plot"))
    }

    fn finalize_plot_3d(&mut self, mut data: Plot3DData) -> Result<Expr, String> {
        let bounds = plot::auto_bounds_3d(&data);
        data.x_min = bounds.0;
        data.x_max = bounds.1;
        data.y_min = bounds.2;
        data.y_max = bounds.3;
        data.z_min = bounds.4;
        data.z_max = bounds.5;
        if data.x_min == data.x_max {
            data.x_min -= 1.0;
            data.x_max += 1.0;
        }
        if data.y_min == data.y_max {
            data.y_min -= 1.0;
            data.y_max += 1.0;
        }
        if data.z_min == data.z_max {
            data.z_min -= 1.0;
            data.z_max += 1.0;
        }
        self.pending_plot = Some(PlotSpec::Plot3D(data));
        Ok(sym("plot"))
    }

    fn eval_ode_expr(
        &mut self,
        e: &Expr,
        dep: &str,
        indep: &str,
    ) -> Result<Expr, String> {
        if !ode_contains_marker(e, dep) {
            return self.eval_expr(e);
        }
        match e {
            Expr::Sym(name) if name == dep => Ok(e.clone()),
            Expr::Call(name, args)
                if name.eq_ignore_ascii_case("diff")
                    || (name == dep && args.len() == 1) =>
            {
                Ok(e.clone())
            }
            Expr::Add(items) => {
                let mut out = Vec::with_capacity(items.len());
                for item in items {
                    out.push(self.eval_ode_expr(item, dep, indep)?);
                }
                Ok(simplify_add(out))
            }
            Expr::Mul(items) => {
                let mut out = Vec::with_capacity(items.len());
                for item in items {
                    out.push(self.eval_ode_expr(item, dep, indep)?);
                }
                Ok(simplify_mul(out))
            }
            Expr::Pow(base, exp) => Ok(simplify_pow(
                self.eval_ode_expr(base, dep, indep)?,
                self.eval_ode_expr(exp, dep, indep)?,
            )),
            Expr::Eq(a, b) => {
                let a = self.eval_ode_expr(a, dep, indep)?;
                let b = self.eval_ode_expr(b, dep, indep)?;
                Ok(eq(simplify(&a), simplify(&b)))
            }
            Expr::List(items) => {
                let mut out = Vec::with_capacity(items.len());
                for item in items {
                    out.push(self.eval_ode_expr(item, dep, indep)?);
                }
                Ok(Expr::List(out))
            }
            Expr::Call(name, args) => {
                let mut out = Vec::with_capacity(args.len());
                for arg in args {
                    out.push(self.eval_ode_expr(arg, dep, indep)?);
                }
                Ok(Expr::Call(name.clone(), out))
            }
            _ => Ok(e.clone()),
        }
    }

    fn eval_call(&mut self, name: &str, args: &[Expr]) -> Result<Expr, String> {
        let lname = name.to_ascii_lowercase();
        match lname.as_str() {
            "diff" => {
                if args.len() < 2 {
                    return Err(format!("diff: expected at least 2 arguments, got {}", args.len()));
                }
                let mut result = self.eval_expr(&args[0])?;
                let mut index = 1usize;
                while index < args.len() {
                    let var = match &args[index] {
                        Expr::Sym(s) => s.clone(),
                        _ => return Err("diff: expected a variable".to_string()),
                    };
                    index += 1;
                    let mut times = 1i128;
                    if index < args.len() {
                        let value = self.eval_expr(&args[index])?;
                        if let Some(order) = value.as_int() {
                            if !(0..=16).contains(&order) {
                                return Err(
                                    "diff: derivative order must be a small non-negative integer"
                                        .to_string(),
                                );
                            }
                            times = order;
                            index += 1;
                        } else if matches!(&args[index], Expr::Sym(_)) {
                            // A following variable starts another partial derivative.
                        } else if let Some(order) = value.as_float() {
                            if order < 0.0 || order > 16.0 || order.fract() != 0.0 {
                                return Err(
                                    "diff: derivative order must be a small non-negative integer"
                                        .to_string(),
                                );
                            }
                            times = order as i128;
                            index += 1;
                        } else {
                            return Err(
                                "diff: derivative order must be a small non-negative integer"
                                    .to_string(),
                            );
                        }
                    }
                    for _ in 0..times {
                        result = differentiate(&result, &var)?;
                    }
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
                let evaluated = self.eval_expr(&args[0])?;
                let equations = match evaluated {
                    Expr::List(items) if !items.is_empty() => items,
                    Expr::List(_) => return Err("solve: equation list is empty".to_string()),
                    other => vec![other],
                };
                let vars = match &args[1] {
                    Expr::Sym(s) => vec![s.clone()],
                    Expr::List(items) if !items.is_empty() => {
                        let mut out = Vec::with_capacity(items.len());
                        for item in items {
                            match item {
                                Expr::Sym(s) => out.push(s.clone()),
                                _ => {
                                    return Err(
                                        "solve: variable list must contain symbols".to_string()
                                    );
                                }
                            }
                        }
                        out
                    }
                    Expr::List(_) => return Err("solve: variable list is empty".to_string()),
                    _ => return Err("solve: second argument must be a variable or list of variables".to_string()),
                };
                if equations.len() == 1 && vars.len() == 1 {
                    solve(&equations[0], &vars[0])
                } else if equations.len() == 1 {
                    // One equation in several variables: express the last listed variable as a
                    // function of the others (for example the upper/lower branches of a circle).
                    let equation = &equations[0];
                    let mut errors = Vec::new();
                    for var in vars.iter().rev() {
                        match solve(equation, var) {
                            Ok(result) => return Ok(result),
                            Err(error) => errors.push(error),
                        }
                    }
                    return Err(format!(
                        "solve: could not solve equation for any listed variable ({})",
                        errors.join("; ")
                    ));
                } else {
                    solve_system(&equations, &vars)
                }
            }
            "nsolve" => {
                if args.len() != 3 && args.len() != 4 {
                    return Err(format!(
                        "nsolve: expected (equation, variable, guess) or (equation, variable, a, b), got {} arguments",
                        args.len()
                    ));
                }
                let equation = self.eval_expr(&args[0])?;
                let field = match equation {
                    Expr::Eq(lhs, rhs) => simplify_add(vec![
                        *lhs,
                        simplify_mul(vec![num(-1), *rhs]),
                    ]),
                    other => other,
                };
                let var = match &args[1] {
                    Expr::Sym(s) => s.clone(),
                    _ => return Err("nsolve: second argument must be a variable".to_string()),
                };
                let value = if args.len() == 3 {
                    let guess = self.numeric_bound(&args[2])?;
                    crate::numeric::newton(&field, &var, guess)?
                } else {
                    let a = self.numeric_bound(&args[2])?;
                    let b = self.numeric_bound(&args[3])?;
                    crate::numeric::bisection(&field, &var, a, b)?
                };
                Ok(Expr::List(vec![eq(sym(&var), crate::numeric::numeric_number(value))]))
            }
            "find_root" | "findroot" => {
                if args.len() != 4 {
                    return Err(format!(
                        "find_root: expected (equation, variable, a, b), got {} arguments",
                        args.len()
                    ));
                }
                let equation = self.eval_expr(&args[0])?;
                let field = match equation {
                    Expr::Eq(lhs, rhs) => simplify_add(vec![
                        *lhs,
                        simplify_mul(vec![num(-1), *rhs]),
                    ]),
                    other => other,
                };
                let var = match &args[1] {
                    Expr::Sym(s) => s.clone(),
                    _ => return Err("find_root: second argument must be a variable".to_string()),
                };
                let a = self.numeric_bound(&args[2])?;
                let b = self.numeric_bound(&args[3])?;
                let value = crate::numeric::bisection(&field, &var, a, b)?;
                Ok(crate::numeric::numeric_number(value))
            }
            "trace" => {
                let value = self.eval_expr(&one_arg(&lname, args)?)?;
                match value {
                    Expr::Matrix(rows) => {
                        if rows.is_empty() || rows.iter().any(|r| r.len() != rows.len()) {
                            return Err("trace: argument must be a square matrix".to_string());
                        }
                        let mut terms = Vec::new();
                        for (i, row) in rows.iter().enumerate() {
                            terms.push(row[i].clone());
                        }
                        Ok(simplify_add(terms))
                    }
                    _ => Err("trace: argument must be a matrix".to_string()),
                }
            }
            "rank" | "matrix_rank" => {
                let value = self.eval_expr(&one_arg(&lname, args)?)?;
                match value {
                    Expr::Matrix(rows) => Ok(num(matrix_rank(&rows)?)),
                    _ => Err("rank: argument must be a matrix".to_string()),
                }
            }
            "ident" | "identity" => {
                let value = self.eval_expr(&one_arg(&lname, args)?)?;
                let n = value
                    .as_int()
                    .ok_or_else(|| "ident: size must be an integer".to_string())?;
                if !(1..=16).contains(&n) {
                    return Err("ident: size must be between 1 and 16".to_string());
                }
                Ok(Expr::Matrix(identity_rows(n as usize)))
            }
            "charpoly" => {
                if args.len() != 2 {
                    return Err(format!("charpoly: expected 2 arguments, got {}", args.len()));
                }
                let matrix = self.eval_expr(&args[0])?;
                let var = match &args[1] {
                    Expr::Sym(s) => s.clone(),
                    _ => return Err("charpoly: second argument must be a variable".to_string()),
                };
                match matrix {
                    Expr::Matrix(rows) => Ok(matrix_charpoly(&rows, &var)?),
                    _ => Err("charpoly: first argument must be a matrix".to_string()),
                }
            }
            "eigenvalues" | "eigvals" => {
                let value = self.eval_expr(&one_arg(&lname, args)?)?;
                match value {
                    Expr::Matrix(rows) => {
                        let poly = matrix_charpoly(&rows, "__mc_lambda")?;
                        let solved = solve(&poly, "__mc_lambda")?;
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
                        Ok(Expr::List(roots))
                    }
                    _ => Err("eigenvalues: argument must be a matrix".to_string()),
                }
            }
            "laplace" => {
                if args.len() != 3 {
                    return Err(format!("laplace: expected 3 arguments, got {}", args.len()));
                }
                let expr = self.eval_expr(&args[0])?;
                let t = match &args[1] {
                    Expr::Sym(s) => s.clone(),
                    _ => return Err("laplace: second argument must be a variable".to_string()),
                };
                let s = match &args[2] {
                    Expr::Sym(s) => s.clone(),
                    _ => return Err("laplace: third argument must be a variable".to_string()),
                };
                crate::transforms::laplace(&expr, &t, &s)
            }
            "ilaplace" => {
                if args.len() != 3 {
                    return Err(format!("ilaplace: expected 3 arguments, got {}", args.len()));
                }
                let expr = self.eval_expr(&args[0])?;
                let s = match &args[1] {
                    Expr::Sym(s) => s.clone(),
                    _ => return Err("ilaplace: second argument must be a variable".to_string()),
                };
                let t = match &args[2] {
                    Expr::Sym(s) => s.clone(),
                    _ => return Err("ilaplace: third argument must be a variable".to_string()),
                };
                crate::transforms::ilaplace(&expr, &s, &t)
            }
            "ode2" | "dsolve" | "odesolve" => {
                if args.len() != 3 {
                    return Err(format!(
                        "ode2: expected 3 arguments (equation, y, x), got {}",
                        args.len()
                    ));
                }
                let indep = match &args[2] {
                    Expr::Sym(s) => s.clone(),
                    _ => return Err("ode2: third argument must be the independent variable".to_string()),
                };
                let dep = match &args[1] {
                    Expr::Sym(s) => s.clone(),
                    Expr::Call(name, fargs)
                        if fargs.len() == 1
                            && matches!(&fargs[0], Expr::Sym(s) if s == &indep) =>
                    {
                        name.clone()
                    }
                    _ => {
                        return Err(
                            "ode2: second argument must be the dependent variable".to_string()
                        );
                    }
                };
                let equation = self.eval_ode_expr(&args[0], &dep, &indep)?;
                crate::ode::solve_ode(&equation, &dep, &indep)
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
            "taylor" | "series" => {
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
            "polar" => {
                let z = self.eval_expr(&one_arg(&lname, args)?)?;
                Ok(Expr::List(vec![
                    simplify(&crate::complex::modulus_expr(&z)),
                    simplify(&crate::complex::argument_expr(&z)),
                ]))
            }
            "rect" => {
                if args.len() != 2 {
                    return Err(format!("rect: expected 2 arguments, got {}", args.len()));
                }
                let r = self.eval_expr(&args[0])?;
                let theta = self.eval_expr(&args[1])?;
                let value = simplify_add(vec![
                    simplify_mul(vec![r.clone(), simplify_call("cos", vec![theta.clone()])]),
                    simplify_mul(vec![
                        sym("%i"),
                        r,
                        simplify_call("sin", vec![theta]),
                    ]),
                ]);
                Ok(value)
            }
            "complex" => {
                if args.len() != 2 {
                    return Err(format!("complex: expected 2 arguments, got {}", args.len()));
                }
                let re = self.eval_expr(&args[0])?;
                let im = self.eval_expr(&args[1])?;
                Ok(simplify_add(vec![
                    re,
                    simplify_mul(vec![sym("%i"), im]),
                ]))
            }
            "cis" => {
                let theta = self.eval_expr(&one_arg(&lname, args)?)?;
                Ok(simplify_add(vec![
                    simplify_call("cos", vec![theta.clone()]),
                    simplify_mul(vec![
                        sym("%i"),
                        simplify_call("sin", vec![theta]),
                    ]),
                ]))
            }
            "roots" | "nthroots" => {
                if args.len() != 2 {
                    return Err(format!("roots: expected 2 arguments, got {}", args.len()));
                }
                let z = self.eval_expr(&args[0])?;
                let n_expr = self.eval_expr(&args[1])?;
                let n = n_expr
                    .as_int()
                    .ok_or_else(|| "roots: root count must be an integer".to_string())?;
                if !(1..=64).contains(&n) {
                    return Err("roots: root count must be between 1 and 64".to_string());
                }
                let r = simplify_pow(crate::complex::modulus_expr(&z), crate::ast::rat(1, n));
                let theta = crate::complex::argument_expr(&z);
                let mut out = Vec::new();
                for k in 0..n {
                    let angle = simplify_mul(vec![
                        crate::ast::rat(1, n),
                        simplify_add(vec![
                            theta.clone(),
                            simplify_mul(vec![num(2 * k), sym("%pi")]),
                        ]),
                    ]);
                    let root = simplify_mul(vec![
                        r.clone(),
                        simplify_add(vec![
                            simplify_call("cos", vec![angle.clone()]),
                            simplify_mul(vec![
                                sym("%i"),
                                simplify_call("sin", vec![angle]),
                            ]),
                        ]),
                    ]);
                    out.push(root);
                }
                Ok(Expr::List(out))
            }
            "rectform" => {
                let z = self.eval_expr(&one_arg(&lname, args)?)?;
                let real = crate::complex::real_part_expr(&z);
                let imag = crate::complex::imag_part_expr(&z);
                Ok(simplify_add(vec![
                    real,
                    simplify_mul(vec![sym("%i"), imag]),
                ]))
            }
            "polarform" => {
                let z = self.eval_expr(&one_arg(&lname, args)?)?;
                let radius = simplify(&crate::complex::modulus_expr(&z));
                let angle = simplify(&crate::complex::argument_expr(&z));
                Ok(simplify_mul(vec![
                    radius,
                    simplify_call(
                        "exp",
                        vec![simplify_mul(vec![sym("%i"), angle])],
                    ),
                ]))
            }
            "allroots" | "complex_roots" | "croots" => {
                if args.is_empty() || args.len() > 2 {
                    return Err(format!(
                        "allroots: expected (polynomial[, variable]), got {} arguments",
                        args.len()
                    ));
                }
                let mut poly = self.eval_expr(&args[0])?;
                if let Expr::Eq(lhs, rhs) = poly {
                    poly = simplify_add(vec![*lhs, simplify_mul(vec![num(-1), *rhs])]);
                }
                let var = if args.len() == 2 {
                    match &args[1] {
                        Expr::Sym(s) => s.clone(),
                        _ => return Err("allroots: second argument must be a variable".to_string()),
                    }
                } else {
                    let mut symbols = Vec::new();
                    collect_free_symbols(&poly, &mut symbols);
                    if symbols.len() != 1 {
                        return Err(
                            "allroots: polynomial must contain exactly one variable unless one is given"
                                .to_string(),
                        );
                    }
                    symbols.remove(0)
                };
                let roots = crate::complex::all_roots(&poly, &var)?;
                let items = roots
                    .into_iter()
                    .map(|root| eq(sym(&var), clean_complex_expr(root)))
                    .collect();
                Ok(Expr::List(items))
            }
            "riemann_sphere" => {
                let z = self.eval_expr(&one_arg(&lname, args)?)?;
                let x = simplify(&crate::complex::real_part_expr(&z));
                let y = simplify(&crate::complex::imag_part_expr(&z));
                let r2 = simplify_add(vec![
                    simplify_pow(x.clone(), num(2)),
                    simplify_pow(y.clone(), num(2)),
                ]);
                let den = simplify_add(vec![r2.clone(), num(1)]);
                let inv = simplify_pow(den, num(-1));
                Ok(Expr::List(vec![
                    simplify_mul(vec![num(2), x, inv.clone()]),
                    simplify_mul(vec![num(2), y, inv.clone()]),
                    simplify_mul(vec![simplify_add(vec![r2, num(-1)]), inv]),
                ]))
            }
            "riemann_sphere_inverse" => {
                if args.len() != 3 {
                    return Err(format!(
                        "riemann_sphere_inverse: expected (X, Y, Z), got {} arguments",
                        args.len()
                    ));
                }
                let x = self.eval_expr(&args[0])?;
                let y = self.eval_expr(&args[1])?;
                let z = self.eval_expr(&args[2])?;
                let numerator = simplify_add(vec![x, simplify_mul(vec![sym("%i"), y])]);
                let denominator = simplify_add(vec![num(1), simplify_mul(vec![num(-1), z])]);
                Ok(simplify_mul(vec![
                    numerator,
                    simplify_pow(denominator, num(-1)),
                ]))
            }
            "complex_power" | "cpow" => {
                if args.len() != 2 {
                    return Err(format!("complex_power: expected (z, w), got {} arguments", args.len()));
                }
                let z = self.eval_expr(&args[0])?;
                let w = self.eval_expr(&args[1])?;
                if let Some(n) = w.as_int() {
                    if n.abs() <= 64 {
                        return Ok(simplify_pow(z, w));
                    }
                }
                let log_z = simplify_call("log", vec![z]);
                let exponent = simplify(&expand(&simplify_mul(vec![w, log_z])));
                Ok(simplify_call("exp", vec![exponent]))
            }
            "continuous" => {
                if args.len() != 3 {
                    return Err(format!("continuous: expected (expr, z, point), got {} arguments", args.len()));
                }
                let expr = self.eval_expr(&args[0])?;
                let var = match &args[1] {
                    Expr::Sym(s) => s.clone(),
                    _ => return Err("continuous: second argument must be a variable".to_string()),
                };
                let point = self.eval_expr(&args[2])?;
                let at_point = simplify(&substitute_expr(&expr, &sym(&var), &point));
                let lim = match limit_expr(&expr, &var, &point) {
                    Ok(v) => v,
                    Err(_) => return Ok(sym("false")),
                };
                let diff = simplify(&ratsimp(&simplify_add(vec![
                    at_point,
                    simplify_mul(vec![num(-1), lim]),
                ])));
                Ok(if diff.is_zero() { sym("true") } else { sym("false") })
            }
            "joukowsky_airfoil" => {
                if args.len() != 2 {
                    return Err(format!(
                        "joukowsky_airfoil: expected (center, radius), got {} arguments",
                        args.len()
                    ));
                }
                let center_expr = self.eval_expr(&args[0])?;
                let center = crate::complex::eval_complex(&center_expr, &[])
                    .ok_or_else(|| "joukowsky_airfoil: center must be a complex number".to_string())?;
                let radius = self.numeric_bound(&args[1])?;
                if radius <= 0.0 || !radius.is_finite() {
                    return Err("joukowsky_airfoil: radius must be positive".to_string());
                }
                let samples = 360usize;
                let mut points = Vec::with_capacity(samples + 1);
                for k in 0..=samples {
                    let theta = 2.0 * std::f64::consts::PI * k as f64 / samples as f64;
                    let zeta = center.add(
                        crate::complex::C64::new(theta.cos(), theta.sin()).scale(radius),
                    );
                    if let Some(inverse) = crate::complex::C64::one().div(zeta) {
                        let mapped = zeta.add(inverse);
                        if mapped.is_finite() && mapped.abs() < 1e6 {
                            points.push([mapped.re, mapped.im]);
                        }
                    }
                }
                if points.len() < 2 {
                    return Err("joukowsky_airfoil: circle does not map to a finite curve".to_string());
                }
                let data = Plot2DData {
                    title: "Joukowsky airfoil".to_string(),
                    x_min: 0.0,
                    x_max: 0.0,
                    y_min: 0.0,
                    y_max: 0.0,
                    curves: vec![Curve2D {
                        label: "w = z + 1/z".to_string(),
                        segments: vec![points],
                    }],
                    contours: Vec::new(),
                    points: Vec::new(),
                    density: None,
                };
                self.finalize_plot_2d(data)
            }
            "complex_parts" => {
                if args.len() < 2 || args.len() > 4 {
                    return Err(format!(
                        "complex_parts: expected (expr, z) or (expr, z, x, y), got {} arguments",
                        args.len()
                    ));
                }
                let expr = self.eval_expr(&args[0])?;
                let zvar = match &args[1] {
                    Expr::Sym(s) => s.clone(),
                    _ => return Err("complex_parts: second argument must be a variable".to_string()),
                };
                let xname = if args.len() >= 3 {
                    match &args[2] {
                        Expr::Sym(s) => s.clone(),
                        _ => return Err("complex_parts: x must be a symbol".to_string()),
                    }
                } else if zvar == "x" {
                    "u".to_string()
                } else {
                    "x".to_string()
                };
                let yname = if args.len() == 4 {
                    match &args[3] {
                        Expr::Sym(s) => s.clone(),
                        _ => return Err("complex_parts: y must be a symbol".to_string()),
                    }
                } else if zvar == "y" {
                    "v".to_string()
                } else {
                    "y".to_string()
                };
                let substituted = substitute_expr(
                    &expr,
                    &sym(&zvar),
                    &simplify_add(vec![
                        sym(&xname),
                        simplify_mul(vec![sym("%i"), sym(&yname)]),
                    ]),
                );
                let (u, v) = crate::complex::split_complex_parts(&substituted)
                    .ok_or_else(|| "complex_parts: could not split expression into real and imaginary parts".to_string())?;
                Ok(Expr::List(vec![simplify(&u), simplify(&v)]))
            }
            "cauchy_riemann" => {
                if args.len() < 2 || args.len() > 4 {
                    return Err(format!(
                        "cauchy_riemann: expected (expr, z) or (expr, z, x, y), got {} arguments",
                        args.len()
                    ));
                }
                let expr = self.eval_expr(&args[0])?;
                let zvar = match &args[1] {
                    Expr::Sym(s) => s.clone(),
                    _ => return Err("cauchy_riemann: second argument must be a variable".to_string()),
                };
                let xname = if args.len() >= 3 {
                    match &args[2] {
                        Expr::Sym(s) => s.clone(),
                        _ => return Err("cauchy_riemann: x must be a symbol".to_string()),
                    }
                } else if zvar == "x" {
                    "u".to_string()
                } else {
                    "x".to_string()
                };
                let yname = if args.len() == 4 {
                    match &args[3] {
                        Expr::Sym(s) => s.clone(),
                        _ => return Err("cauchy_riemann: y must be a symbol".to_string()),
                    }
                } else if zvar == "y" {
                    "v".to_string()
                } else {
                    "y".to_string()
                };
                let substituted = substitute_expr(
                    &expr,
                    &sym(&zvar),
                    &simplify_add(vec![
                        sym(&xname),
                        simplify_mul(vec![sym("%i"), sym(&yname)]),
                    ]),
                );
                let (u, v) = crate::complex::split_complex_parts(&substituted)
                    .ok_or_else(|| "cauchy_riemann: could not split expression".to_string())?;
                let u = simplify(&u);
                let v = simplify(&v);
                let ux = differentiate(&u, &xname)?;
                let uy = differentiate(&u, &yname)?;
                let vx = differentiate(&v, &xname)?;
                let vy = differentiate(&v, &yname)?;
                let real_eq = simplify(&ratsimp(&simplify_add(vec![
                    ux,
                    simplify_mul(vec![num(-1), vy]),
                ])));
                let imag_eq = simplify(&ratsimp(&simplify_add(vec![
                    uy,
                    vx,
                ])));
                Ok(Expr::List(vec![real_eq, imag_eq]))
            }
            "analytic" | "holomorphic" => {
                if args.len() != 2 {
                    return Err(format!("analytic: expected 2 arguments, got {}", args.len()));
                }
                let expr = self.eval_expr(&args[0])?;
                let zvar = match &args[1] {
                    Expr::Sym(s) => s.clone(),
                    _ => return Err("analytic: second argument must be a variable".to_string()),
                };
                let xname = if zvar == "x" { "u" } else { "x" };
                let yname = if zvar == "y" { "v" } else { "y" };
                let substituted = substitute_expr(
                    &expr,
                    &sym(&zvar),
                    &simplify_add(vec![
                        sym(xname),
                        simplify_mul(vec![sym("%i"), sym(yname)]),
                    ]),
                );
                let Some((u, v)) = crate::complex::split_complex_parts(&substituted) else {
                    return Ok(sym("false"));
                };
                let u = simplify(&u);
                let v = simplify(&v);
                let ux = differentiate(&u, xname)?;
                let uy = differentiate(&u, yname)?;
                let vx = differentiate(&v, xname)?;
                let vy = differentiate(&v, yname)?;
                let r1 = simplify(&ratsimp(&simplify_add(vec![ux, simplify_mul(vec![num(-1), vy])])));
                let r2 = simplify(&ratsimp(&simplify_add(vec![uy, vx])));
                Ok(if r1.is_zero() && r2.is_zero() {
                    sym("true")
                } else {
                    sym("false")
                })
            }
            "complex_diff" | "cdiff" => {
                if args.len() != 2 {
                    return Err(format!("complex_diff: expected 2 arguments, got {}", args.len()));
                }
                let expr = self.eval_expr(&args[0])?;
                let var = match &args[1] {
                    Expr::Sym(s) => s.clone(),
                    _ => return Err("complex_diff: second argument must be a variable".to_string()),
                };
                Ok(simplify(&differentiate(&expr, &var)?))
            }
            "contour_integral" | "complex_integral" => {
                if args.len() != 3 {
                    return Err(format!(
                        "contour_integral: expected (expr, z, path), got {} arguments",
                        args.len()
                    ));
                }
                let expr = self.eval_expr(&args[0])?;
                let zvar = match &args[1] {
                    Expr::Sym(s) => s.clone(),
                    _ => return Err("contour_integral: second argument must be a variable".to_string()),
                };
                let path_expr = self.eval_expr(&args[2])?;
                let path = crate::complex::parse_complex_path(&path_expr)?;
                let value = crate::complex::contour_integral_numeric(&expr, &zvar, &path)?;
                Ok(clean_complex_expr(value))
            }
            "winding_number" => {
                if args.len() != 2 {
                    return Err(format!("winding_number: expected (path, point), got {} arguments", args.len()));
                }
                let path_expr = self.eval_expr(&args[0])?;
                let path = crate::complex::parse_complex_path(&path_expr)?;
                let point_expr = self.eval_expr(&args[1])?;
                let point = crate::complex::eval_complex(&point_expr, &[])
                    .ok_or_else(|| "winding_number: point must be a complex number".to_string())?;
                let value = crate::complex::winding_number(&path, point)?;
                Ok(crate::complex::complex_to_expr(crate::complex::C64::real(value)))
            }
            "residue" => {
                if args.len() != 3 {
                    return Err(format!("residue: expected (expr, z, point), got {} arguments", args.len()));
                }
                let expr = self.eval_expr(&args[0])?;
                let var = match &args[1] {
                    Expr::Sym(s) => s.clone(),
                    _ => return Err("residue: second argument must be a variable".to_string()),
                };
                let point = self.eval_expr(&args[2])?;
                Ok(simplify(&crate::complex::residue(&expr, &var, &point)?))
            }
            "laurent" | "laurent_series" => {
                if args.len() != 4 {
                    return Err(format!(
                        "laurent: expected (expr, z, point, order), got {} arguments",
                        args.len()
                    ));
                }
                let expr = self.eval_expr(&args[0])?;
                let var = match &args[1] {
                    Expr::Sym(s) => s.clone(),
                    _ => return Err("laurent: second argument must be a variable".to_string()),
                };
                let point = self.eval_expr(&args[2])?;
                let order_expr = self.eval_expr(&args[3])?;
                let order = order_expr
                    .as_int()
                    .ok_or_else(|| "laurent: order must be an integer".to_string())?;
                Ok(crate::complex::laurent_series(&expr, &var, &point, order)?)
            }
            "singularity" | "classify_singularity" => {
                if args.len() != 3 {
                    return Err(format!(
                        "singularity: expected (expr, z, point), got {} arguments",
                        args.len()
                    ));
                }
                let expr = self.eval_expr(&args[0])?;
                let var = match &args[1] {
                    Expr::Sym(s) => s.clone(),
                    _ => return Err("singularity: second argument must be a variable".to_string()),
                };
                let point = self.eval_expr(&args[2])?;
                let (kind, order) = crate::complex::classify_singularity(&expr, &var, &point)?;
                Ok(Expr::List(vec![sym(kind), num(order)]))
            }
            "cauchy_integral" => {
                if args.len() != 3 && args.len() != 4 {
                    return Err(format!(
                        "cauchy_integral: expected (expr, z, z0[, n]), got {} arguments",
                        args.len()
                    ));
                }
                let expr = self.eval_expr(&args[0])?;
                let var = match &args[1] {
                    Expr::Sym(s) => s.clone(),
                    _ => return Err("cauchy_integral: second argument must be a variable".to_string()),
                };
                let point = self.eval_expr(&args[2])?;
                let n = if args.len() == 4 {
                    self.eval_expr(&args[3])?
                        .as_int()
                        .ok_or_else(|| "cauchy_integral: n must be an integer".to_string())?
                } else {
                    0
                };
                if !(0..=12).contains(&n) {
                    return Err("cauchy_integral: derivative order must be between 0 and 12".to_string());
                }
                let mut value = expr;
                for _ in 0..n {
                    value = differentiate(&value, &var)?;
                }
                let mut factorial = 1i128;
                for k in 2..=n {
                    factorial *= k;
                }
                let at_point = simplify(&substitute_expr(&value, &sym(&var), &point));
                Ok(simplify_mul(vec![
                    crate::ast::rat(1, factorial),
                    at_point,
                ]))
            }
            "domain_coloring" | "complex_plot" | "complex_domain" => {
                if args.len() < 3 || args.len() > 4 {
                    return Err(format!(
                        "domain_coloring: expected (expr, [x,a,b], [y,c,d][, resolution]), got {} arguments",
                        args.len()
                    ));
                }
                let expr = self.eval_expr(&args[0])?;
                let ((_, x_min, x_max), at) = self.parse_plot_range_at(args, 1)?;
                let ((_, y_min, y_max), at) = self.parse_plot_range_at(args, at)?;
                let mut width = 140usize;
                let mut height = 100usize;
                if at < args.len() {
                    let res = self.eval_expr(&args[at])?;
                    if let Expr::List(items) = res {
                        if items.len() != 2 {
                            return Err("domain_coloring: resolution must be an integer or [width, height]".to_string());
                        }
                        width = items[0].as_int().unwrap_or(140).clamp(16, 400) as usize;
                        height = items[1].as_int().unwrap_or(100).clamp(16, 400) as usize;
                    } else {
                        let r = res.as_int().unwrap_or(140).clamp(32, 400) as usize;
                        width = r;
                        height = (r * 3 / 4).max(32);
                    }
                    if at + 1 != args.len() {
                        return Err("domain_coloring: unexpected extra arguments".to_string());
                    }
                }
                let density = crate::complex::domain_coloring_grid(
                    &expr,
                    x_min,
                    x_max,
                    y_min,
                    y_max,
                    width,
                    height,
                );
                let data = Plot2DData {
                    title: format!("Domain coloring of {}", plain(&args[0])),
                    x_min: x_min.min(x_max),
                    x_max: x_min.max(x_max),
                    y_min: y_min.min(y_max),
                    y_max: y_min.max(y_max),
                    curves: Vec::new(),
                    contours: Vec::new(),
                    points: Vec::new(),
                    density: Some(density),
                };
                self.finalize_plot_2d(data)
            }
            "analytic_landscape" | "complex_landscape" => {
                if args.len() < 3 {
                    return Err(format!(
                        "analytic_landscape: expected (expr, [x,a,b], [y,c,d]), got {} arguments",
                        args.len()
                    ));
                }
                let expr = self.eval_expr(&args[0])?;
                let ((_, x_min, x_max), at) = self.parse_plot_range_at(args, 1)?;
                let ((_, y_min, y_max), at) = self.parse_plot_range_at(args, at)?;
                if at != args.len() {
                    return Err("analytic_landscape: unexpected extra arguments".to_string());
                }
                let mesh = crate::complex::complex_modulus_mesh(
                    &expr,
                    x_min,
                    x_max,
                    y_min,
                    y_max,
                    42,
                )
                .ok_or_else(|| "analytic_landscape: expression has no finite values on the range".to_string())?;
                let data = Plot3DData {
                    title: format!("|{}| landscape", plain(&args[0])),
                    x_min: x_min.min(x_max),
                    x_max: x_min.max(x_max),
                    y_min: y_min.min(y_max),
                    y_max: y_min.max(y_max),
                    z_min: 0.0,
                    z_max: 0.0,
                    meshes: vec![mesh],
                    curves: Vec::new(),
                    points: Vec::new(),
                };
                self.finalize_plot_3d(data)
            }
            "mandelbrot_plot" | "plot_mandelbrot" => {
                let (x_min, x_max, y_min, y_max, max_iter, at) = if args.is_empty() {
                    (-2.2, 1.0, -1.3, 1.3, 150i128, 0usize)
                } else {
                    let ((_, x_min, x_max), at) = self.parse_plot_range_at(args, 0)?;
                    let ((_, y_min, y_max), at) = self.parse_plot_range_at(args, at)?;
                    let max_iter = if at < args.len() {
                        self.eval_expr(&args[at])?.as_int().unwrap_or(150)
                    } else {
                        150
                    };
                    let at = if at < args.len() { at + 1 } else { at };
                    (x_min, x_max, y_min, y_max, max_iter, at)
                };
                if at != args.len() {
                    return Err("mandelbrot_plot: unexpected extra arguments".to_string());
                }
                let density = crate::complex::mandelbrot_grid(
                    x_min.min(x_max),
                    x_min.max(x_max),
                    y_min.min(y_max),
                    y_min.max(y_max),
                    180,
                    120,
                    max_iter.clamp(10, 2000) as u32,
                );
                let data = Plot2DData {
                    title: "Mandelbrot set".to_string(),
                    x_min: x_min.min(x_max),
                    x_max: x_min.max(x_max),
                    y_min: y_min.min(y_max),
                    y_max: y_min.max(y_max),
                    curves: Vec::new(),
                    contours: Vec::new(),
                    points: Vec::new(),
                    density: Some(density),
                };
                self.finalize_plot_2d(data)
            }
            "julia_plot" | "plot_julia" => {
                if args.is_empty() {
                    return Err("julia_plot: expected a complex parameter c".to_string());
                }
                let c_expr = self.eval_expr(&args[0])?;
                let c = crate::complex::eval_complex(&c_expr, &[])
                    .ok_or_else(|| "julia_plot: parameter c must be a complex number".to_string())?;
                let (x_min, x_max, y_min, y_max, max_iter, at) = if args.len() == 1 {
                    (-1.6, 1.6, -1.6, 1.6, 150i128, 1usize)
                } else {
                    let ((_, x_min, x_max), at) = self.parse_plot_range_at(args, 1)?;
                    let ((_, y_min, y_max), at) = self.parse_plot_range_at(args, at)?;
                    let max_iter = if at < args.len() {
                        self.eval_expr(&args[at])?.as_int().unwrap_or(150)
                    } else {
                        150
                    };
                    let at = if at < args.len() { at + 1 } else { at };
                    (x_min, x_max, y_min, y_max, max_iter, at)
                };
                if at != args.len() {
                    return Err("julia_plot: unexpected extra arguments".to_string());
                }
                let density = crate::complex::julia_grid(
                    c,
                    x_min.min(x_max),
                    x_min.max(x_max),
                    y_min.min(y_max),
                    y_min.max(y_max),
                    180,
                    120,
                    max_iter.clamp(10, 2000) as u32,
                );
                let data = Plot2DData {
                    title: format!("Julia set c = {}", plain(&c_expr)),
                    x_min: x_min.min(x_max),
                    x_max: x_min.max(x_max),
                    y_min: y_min.min(y_max),
                    y_max: y_min.max(y_max),
                    curves: Vec::new(),
                    contours: Vec::new(),
                    points: Vec::new(),
                    density: Some(density),
                };
                self.finalize_plot_2d(data)
            }
            "conformal_map" | "complex_mapping" | "mapping_plot" => {
                if args.len() < 3 || args.len() > 4 {
                    return Err(format!(
                        "conformal_map: expected (expr, [x,a,b], [y,c,d][, grid]), got {} arguments",
                        args.len()
                    ));
                }
                let expr = self.eval_expr(&args[0])?;
                let ((_, x_min, x_max), at) = self.parse_plot_range_at(args, 1)?;
                let ((_, y_min, y_max), at) = self.parse_plot_range_at(args, at)?;
                let lines = if at < args.len() {
                    self.eval_expr(&args[at])?.as_int().unwrap_or(11).clamp(3, 25) as usize
                } else {
                    11
                };
                let curves = crate::complex::conformal_grid_curves(
                    &expr, x_min, x_max, y_min, y_max, lines,
                );
                if curves.iter().all(|c| c.segments.is_empty()) {
                    return Err("conformal_map: no finite mapped curves in the range".to_string());
                }
                let data = Plot2DData {
                    title: format!("Conformal map w = {}", plain(&args[0])),
                    x_min: 0.0,
                    x_max: 0.0,
                    y_min: 0.0,
                    y_max: 0.0,
                    curves,
                    contours: Vec::new(),
                    points: Vec::new(),
                    density: None,
                };
                self.finalize_plot_2d(data)
            }
            "mobius" | "linear_fractional" => {
                if args.len() != 5 {
                    return Err(format!("mobius: expected (a, b, c, d, z), got {} arguments", args.len()));
                }
                let a = self.eval_expr(&args[0])?;
                let b = self.eval_expr(&args[1])?;
                let c = self.eval_expr(&args[2])?;
                let d = self.eval_expr(&args[3])?;
                let z = self.eval_expr(&args[4])?;
                let numerator = simplify_add(vec![
                    simplify_mul(vec![a, z.clone()]),
                    b,
                ]);
                let denominator = simplify_add(vec![
                    simplify_mul(vec![c, z]),
                    d,
                ]);
                Ok(simplify_mul(vec![
                    numerator,
                    simplify_pow(denominator, num(-1)),
                ]))
            }
            "mobius_inverse" => {
                if args.len() != 5 {
                    return Err(format!("mobius_inverse: expected (a, b, c, d, w), got {} arguments", args.len()));
                }
                let a = self.eval_expr(&args[0])?;
                let b = self.eval_expr(&args[1])?;
                let c = self.eval_expr(&args[2])?;
                let d = self.eval_expr(&args[3])?;
                let w = self.eval_expr(&args[4])?;
                let numerator = simplify_add(vec![
                    simplify_mul(vec![d, w.clone()]),
                    simplify_mul(vec![num(-1), b]),
                ]);
                let denominator = simplify_add(vec![
                    simplify_mul(vec![num(-1), c, w]),
                    a,
                ]);
                Ok(simplify_mul(vec![
                    numerator,
                    simplify_pow(denominator, num(-1)),
                ]))
            }
            "joukowsky" => {
                let z = self.eval_expr(&one_arg(&lname, args)?)?;
                Ok(simplify_add(vec![
                    z.clone(),
                    simplify_pow(z, num(-1)),
                ]))
            }
            "joukowsky_inverse" => {
                let w = self.eval_expr(&one_arg(&lname, args)?)?;
                let half_w = simplify_mul(vec![crate::ast::rat(1, 2), w.clone()]);
                let root = simplify_pow(
                    simplify_add(vec![
                        simplify_mul(vec![crate::ast::rat(1, 4), simplify_pow(w, num(2))]),
                        num(-1),
                    ]),
                    crate::ast::rat(1, 2),
                );
                Ok(Expr::List(vec![
                    simplify_add(vec![half_w.clone(), root.clone()]),
                    simplify_add(vec![half_w, simplify_mul(vec![num(-1), root])]),
                ]))
            }
            "uniform_flow" => {
                if args.len() > 2 {
                    return Err(format!("uniform_flow: expected (U[, alpha]), got {} arguments", args.len()));
                }
                let u = self.eval_expr(&args[0])?;
                let alpha = if args.len() == 2 {
                    self.eval_expr(&args[1])?
                } else {
                    num(0)
                };
                Ok(simplify_mul(vec![
                    u,
                    simplify_call("exp", vec![simplify_mul(vec![sym("%i"), alpha])]),
                    sym("z"),
                ]))
            }
            "flow_around_circle" => {
                if args.len() < 2 || args.len() > 3 {
                    return Err(format!("flow_around_circle: expected (U, R[, z]), got {} arguments", args.len()));
                }
                let u = self.eval_expr(&args[0])?;
                let radius = self.eval_expr(&args[1])?;
                let z = if args.len() == 3 {
                    self.eval_expr(&args[2])?
                } else {
                    sym("z")
                };
                let r2 = simplify_pow(radius, num(2));
                Ok(simplify_mul(vec![
                    u,
                    simplify_add(vec![
                        z.clone(),
                        simplify_mul(vec![r2, simplify_pow(z, num(-1))]),
                    ]),
                ]))
            }
            "complex_potential" => {
                if args.len() == 1 {
                    let u = self.eval_expr(&args[0])?;
                    Ok(simplify_mul(vec![u, sym("z")]))
                } else if args.len() == 2 {
                    let u = self.eval_expr(&args[0])?;
                    let radius = self.eval_expr(&args[1])?;
                    let r2 = simplify_pow(radius, num(2));
                    Ok(simplify_mul(vec![
                        u,
                        simplify_add(vec![
                            sym("z"),
                            simplify_mul(vec![r2, simplify_pow(sym("z"), num(-1))]),
                        ]),
                    ]))
                } else {
                    Err("complex_potential: expected (U) or (U, R)".to_string())
                }
            }
            "plot2d" | "plot" => {
                if args.len() < 2 {
                    return Err("plot2d: expected a function and a range".to_string());
                }
                let ((var, x_min, x_max), mut at) = self.parse_plot_range_at(args, 1)?;
                let mut y_bounds: Option<(f64, f64)> = None;
                if at < args.len() {
                    if matches!(&args[at], Expr::List(_)) {
                        let (_, y0, y1) = self.parse_range_node(&args[at])?;
                        y_bounds = Some((y0.min(y1), y0.max(y1)));
                        at += 1;
                    } else {
                        return Err("plot2d: unexpected extra arguments".to_string());
                    }
                }
                if at != args.len() {
                    return Err("plot2d: unexpected extra arguments".to_string());
                }
                let expressions = self.plot_function_list(&args[0])?;
                let mut curves = Vec::new();
                for item in expressions {
                    let label = plain(&item);
                    let expr = self.eval_expr(&item)?;
                    let segments = plot::sample_curve_2d(&expr, &var, x_min, x_max);
                    if segments.is_empty() {
                        return Err(format!(
                            "plot2d: {} has no finite values on [{}, {}]",
                            label, x_min, x_max
                        ));
                    }
                    curves.push(Curve2D { label, segments });
                }
                let title = curves
                    .iter()
                    .map(|c| format!("y = {}", c.label))
                    .collect::<Vec<_>>()
                    .join(", ");
                let (y_min, y_max) = y_bounds.unwrap_or((0.0, 0.0));
                let data = Plot2DData {
                    title,
                    x_min,
                    x_max,
                    y_min,
                    y_max,
                    curves,
                    contours: Vec::new(),
                    points: Vec::new(),
                    density: None,
};
                self.finalize_plot_2d(data)
            }
            "plot3d" => {
                if args.len() < 2 {
                    return Err("plot3d: expected a function and two ranges".to_string());
                }
                let ((x_var, x_min, x_max), at) = self.parse_plot_range_at(args, 1)?;
                let ((y_var, y_min, y_max), at) = self.parse_plot_range_at(args, at)?;
                if at != args.len() {
                    return Err("plot3d: unexpected extra arguments".to_string());
                }
                let expressions = self.plot_function_list(&args[0])?;
                let mut meshes = Vec::new();
                for item in expressions {
                    let label = plain(&item);
                    let expr = self.eval_expr(&item)?;
                    let mut mesh =
                        plot::sample_surface_3d(&expr, &x_var, &y_var, x_min, x_max, y_min, y_max, 52);
                    if mesh.triangles.is_empty() {
                        return Err(format!(
                            "plot3d: {} has no finite surface on the given ranges",
                            label
                        ));
                    }
                    mesh.label = label;
                    meshes.push(mesh);
                }
                let title = meshes
                    .iter()
                    .map(|m| format!("z = {}", m.label))
                    .collect::<Vec<_>>()
                    .join(", ");
                let data = Plot3DData {
                    title,
                    x_min,
                    x_max,
                    y_min,
                    y_max,
                    z_min: 0.0,
                    z_max: 0.0,
                    meshes,
                    curves: Vec::new(),
                    points: Vec::new(),
                };
                self.finalize_plot_3d(data)
            }
            "implicit_plot" | "plot_implicit" => {
                if args.len() < 3 {
                    return Err("implicit_plot: expected an equation and two ranges".to_string());
                }
                let ((x_var, x_min, x_max), at) = self.parse_plot_range_at(args, 1)?;
                let ((y_var, y_min, y_max), at) = self.parse_plot_range_at(args, at)?;
                if at != args.len() {
                    return Err("implicit_plot: unexpected extra arguments".to_string());
                }
                let (field, label, is_equation) = self.plot_field(&args[0])?;
                let contours = plot::sample_contours_2d(
                    &field,
                    &x_var,
                    &y_var,
                    x_min,
                    x_max,
                    y_min,
                    y_max,
                    120,
                    Some(&[0.0]),
                );
                if contours.is_empty() {
                    return Err(format!(
                        "implicit_plot: no zero contour for {} in the given ranges",
                        label
                    ));
                }
                let title = if is_equation {
                    label
                } else {
                    format!("{label} = 0")
                };
                let data = Plot2DData {
                    title,
                    x_min: x_min.min(x_max),
                    x_max: x_min.max(x_max),
                    y_min: y_min.min(y_max),
                    y_max: y_min.max(y_max),
                    curves: Vec::new(),
                    contours,
                    points: Vec::new(),
                    density: None,
};
                self.finalize_plot_2d(data)
            }
            "contour_plot" => {
                if args.len() < 3 {
                    return Err("contour_plot: expected an expression and two ranges".to_string());
                }
                let ((x_var, x_min, x_max), at) = self.parse_plot_range_at(args, 1)?;
                let ((y_var, y_min, y_max), at) = self.parse_plot_range_at(args, at)?;
                let mut levels: Option<Vec<f64>> = None;
                let mut level_count = 8usize;
                if at < args.len() {
                    let value = self.eval_expr(&args[at])?;
                    if let Some(count) = value.as_int() {
                        if count < 2 || count > 40 {
                            return Err("contour_plot: level count must be between 2 and 40".to_string());
                        }
                        level_count = count as usize;
                    } else if let Expr::List(items) = value {
                        let mut parsed = Vec::new();
                        for item in items {
                            let v = numeric_eval(&item)
                                .filter(|v| v.is_finite())
                                .ok_or_else(|| "contour_plot: levels must be numeric".to_string())?;
                            parsed.push(v);
                        }
                        if parsed.is_empty() {
                            return Err("contour_plot: empty level list".to_string());
                        }
                        levels = Some(parsed);
                    } else {
                        return Err("contour_plot: expected a level count or list of levels".to_string());
                    }
                    if at + 1 != args.len() {
                        return Err("contour_plot: unexpected extra arguments".to_string());
                    }
                }
                let (field, label, _) = self.plot_field(&args[0])?;
                let contours = if let Some(levels) = levels {
                    plot::sample_contours_2d(
                        &field,
                        &x_var,
                        &y_var,
                        x_min,
                        x_max,
                        y_min,
                        y_max,
                        120,
                        Some(&levels),
                    )
                } else if level_count == 8 {
                    plot::sample_contours_2d(
                        &field,
                        &x_var,
                        &y_var,
                        x_min,
                        x_max,
                        y_min,
                        y_max,
                        100,
                        None,
                    )
                } else {
                    {
                        // Derive explicit levels from min/max of the field on a coarse grid.
                        let mut lo = f64::INFINITY;
                        let mut hi = f64::NEG_INFINITY;
                        let px = 48usize;
                        let py = 48usize;
                        for j in 0..py {
                            let y = y_min + (y_max - y_min) * j as f64 / (py - 1) as f64;
                            for i in 0..px {
                                let x = x_min + (x_max - x_min) * i as f64 / (px - 1) as f64;
                                if let Some(v) = plot::sample_scalar_2(&field, &x_var, x, &y_var, y) {
                                    lo = lo.min(v);
                                    hi = hi.max(v);
                                }
                            }
                        }
                        if lo.is_finite() && hi.is_finite() && hi > lo {
                            let levels: Vec<f64> = (1..=level_count)
                                .map(|k| lo + (hi - lo) * k as f64 / (level_count + 1) as f64)
                                .collect();
                            plot::sample_contours_2d(
                                &field,
                                &x_var,
                                &y_var,
                                x_min,
                                x_max,
                                y_min,
                                y_max,
                                120,
                                Some(&levels),
                            )
                        } else {
                            plot::sample_contours_2d(
                                &field,
                                &x_var,
                                &y_var,
                                x_min,
                                x_max,
                                y_min,
                                y_max,
                                100,
                                None,
                            )
                        }
                    }
                };
                if contours.is_empty() {
                    return Err(format!(
                        "contour_plot: no contours for {} in the given ranges",
                        label
                    ));
                }
                let data = Plot2DData {
                    title: format!("Contours of {}", label),
                    x_min: x_min.min(x_max),
                    x_max: x_min.max(x_max),
                    y_min: y_min.min(y_max),
                    y_max: y_min.max(y_max),
                    curves: Vec::new(),
                    contours,
                    points: Vec::new(),
                    density: None,
};
                self.finalize_plot_2d(data)
            }
            "plot_solve" | "plot_roots" | "plot_solutions" => {
                if args.len() < 2 {
                    return Err("plot_solve: expected an equation and a variable".to_string());
                }
                let var = match &args[1] {
                    Expr::Sym(s) => s.clone(),
                    _ => return Err("plot_solve: second argument must be a variable".to_string()),
                };
                let (field, label, is_equation) = self.plot_field(&args[0])?;
                let equation_label = if is_equation {
                    label
                } else {
                    format!("{label} = 0")
                };
                let solved = solve(&field, &var)?;
                let mut roots = Vec::new();
                let solution_items = match &solved {
                    Expr::List(items) => items.clone(),
                    other => vec![other.clone()],
                };
                for item in solution_items {
                    let root_expr = match item {
                        Expr::Eq(_, rhs) => *rhs,
                        other => other,
                    };
                    if let Some(v) = numeric_eval(&root_expr) {
                        if v.is_finite() && v.abs() < 1e9 {
                            roots.push(v);
                        }
                    }
                }
                let range: Option<(f64, f64)> = match args.len() {
                    2 => None,
                    3 => {
                        let (_, a, b) = self.parse_range_node(&args[2])?;
                        Some((a.min(b), a.max(b)))
                    }
                    4 => {
                        let a = self.numeric_bound(&args[2])?;
                        let b = self.numeric_bound(&args[3])?;
                        Some((a.min(b), a.max(b)))
                    }
                    5 => {
                        if !matches!(&args[2], Expr::Sym(_)) {
                            return Err("plot_solve: expected a variable for the range".to_string());
                        }
                        let a = self.numeric_bound(&args[3])?;
                        let b = self.numeric_bound(&args[4])?;
                        Some((a.min(b), a.max(b)))
                    }
                    _ => return Err("plot_solve: unexpected number of arguments".to_string()),
                };
                let (x_min, x_max) = match range {
                    Some((a, b)) => (a, b),
                    None => {
                        if roots.is_empty() {
                            (-5.0, 5.0)
                        } else {
                            let lo = roots.iter().cloned().fold(f64::INFINITY, f64::min);
                            let hi = roots.iter().cloned().fold(f64::NEG_INFINITY, f64::max);
                            let pad = ((hi - lo) * 0.4).max(1.5);
                            (lo - pad, hi + pad)
                        }
                    }
                };
                let segments = plot::sample_curve_2d(&field, &var, x_min, x_max);
                let mut points = Vec::new();
                for (_index, root) in roots.into_iter().enumerate() {
                    if root >= x_min && root <= x_max {
                        points.push(PlotPoint2D {
                            x: root,
                            y: 0.0,
                            label: format!("{} = {:.4}", var, root),
                        });
                    }
                }
                if segments.is_empty() && points.is_empty() {
                    return Err(format!("plot_solve: nothing to plot for {}", equation_label));
                }
                let curves = if segments.is_empty() {
                    Vec::new()
                } else {
                    vec![Curve2D {
                        label: equation_label.clone(),
                        segments,
                    }]
                };
                let data = Plot2DData {
                    title: format!("Solutions of {}", equation_label),
                    x_min,
                    x_max,
                    y_min: 0.0,
                    y_max: 0.0,
                    curves,
                    contours: Vec::new(),
                    points,
                    density: None,
};
                self.finalize_plot_2d(data)
            }
            "parametric_plot" => {
                let (fx_raw, fy_raw, var, t_min, t_max) = match args {
                    [Expr::List(items), range] if items.len() == 2 => {
                        let (var, a, b) = self.parse_range_node(range)?;
                        (items[0].clone(), items[1].clone(), var, a, b)
                    }
                    [fx, fy, range] => {
                        let (var, a, b) = self.parse_range_node(range)?;
                        (fx.clone(), fy.clone(), var, a, b)
                    }
                    [fx, fy, Expr::Sym(var), a, b] => {
                        let av = self.numeric_bound(a)?;
                        let bv = self.numeric_bound(b)?;
                        (fx.clone(), fy.clone(), var.clone(), av, bv)
                    }
                    _ => {
                        return Err("parametric_plot: expected [f(t), g(t)], [t, a, b]".to_string());
                    }
                };
                let fx = self.eval_expr(&fx_raw)?;
                let fy = self.eval_expr(&fy_raw)?;
                let segments = plot::sample_parametric_2d(&fx, &fy, &var, t_min, t_max);
                if segments.is_empty() {
                    return Err("parametric_plot: no finite curve values in the range".to_string());
                }
                let data = Plot2DData {
                    title: format!(
                        "({}) , ({})",
                        plain(&fx_raw),
                        plain(&fy_raw)
                    ),
                    x_min: 0.0,
                    x_max: 0.0,
                    y_min: 0.0,
                    y_max: 0.0,
                    curves: vec![Curve2D {
                        label: "parametric curve".to_string(),
                        segments,
                    }],
                    contours: Vec::new(),
                    points: Vec::new(),
                    density: None,
};
                self.finalize_plot_2d(data)
            }
            "polar_plot" => {
                let (expr_raw, var, t_min, t_max) = match args {
                    [expr, range] => {
                        let (var, a, b) = self.parse_range_node(range)?;
                        (expr.clone(), var, a, b)
                    }
                    [expr, Expr::Sym(var), a, b] => {
                        let av = self.numeric_bound(a)?;
                        let bv = self.numeric_bound(b)?;
                        (expr.clone(), var.clone(), av, bv)
                    }
                    _ => {
                        return Err("polar_plot: expected an expression and [theta, a, b]".to_string());
                    }
                };
                let expr = self.eval_expr(&expr_raw)?;
                let segments = plot::sample_polar_2d(&expr, &var, t_min, t_max);
                if segments.is_empty() {
                    return Err("polar_plot: no finite values in the range".to_string());
                }
                let data = Plot2DData {
                    title: format!("r = {}", plain(&expr_raw)),
                    x_min: 0.0,
                    x_max: 0.0,
                    y_min: 0.0,
                    y_max: 0.0,
                    curves: vec![Curve2D {
                        label: format!("r = {}", plain(&expr_raw)),
                        segments,
                    }],
                    contours: Vec::new(),
                    points: Vec::new(),
                    density: None,
};
                self.finalize_plot_2d(data)
            }
            "implicit_plot3d" | "plot_implicit3d" | "isosurface" => {
                if args.len() < 4 {
                    return Err("implicit_plot3d: expected an equation and three ranges".to_string());
                }
                let ((x_var, x_min, x_max), at) = self.parse_plot_range_at(args, 1)?;
                let ((y_var, y_min, y_max), at) = self.parse_plot_range_at(args, at)?;
                let ((z_var, z_min, z_max), at) = self.parse_plot_range_at(args, at)?;
                if at != args.len() {
                    return Err("implicit_plot3d: unexpected extra arguments".to_string());
                }
                let (field, label, is_equation) = self.plot_field(&args[0])?;
                let mut mesh = plot::sample_implicit_3d(
                    &field, &x_var, &y_var, &z_var, x_min, x_max, y_min, y_max, z_min, z_max, 22,
                );
                if mesh.triangles.is_empty() {
                    return Err(format!(
                        "implicit_plot3d: no surface found for {} in the given ranges",
                        label
                    ));
                }
                mesh.label = label.clone();
                let title = if is_equation {
                    label
                } else {
                    format!("{label} = 0")
                };
                let data = Plot3DData {
                    title,
                    x_min,
                    x_max,
                    y_min,
                    y_max,
                    z_min,
                    z_max,
                    meshes: vec![mesh],
                    curves: Vec::new(),
                    points: Vec::new(),
                };
                self.finalize_plot_3d(data)
            }
            "parametric_plot3d" => {
                let (fx_raw, fy_raw, fz_raw, var, t_min, t_max) = match args {
                    [Expr::List(items), range] if items.len() == 3 => {
                        let (var, a, b) = self.parse_range_node(range)?;
                        (items[0].clone(), items[1].clone(), items[2].clone(), var, a, b)
                    }
                    [Expr::List(items), Expr::Sym(var), a, b] if items.len() == 3 => {
                        let av = self.numeric_bound(a)?;
                        let bv = self.numeric_bound(b)?;
                        (items[0].clone(), items[1].clone(), items[2].clone(), var.clone(), av, bv)
                    }
                    _ => {
                        return Err("parametric_plot3d: expected [f(t), g(t), h(t)], [t, a, b]".to_string());
                    }
                };
                let fx = self.eval_expr(&fx_raw)?;
                let fy = self.eval_expr(&fy_raw)?;
                let fz = self.eval_expr(&fz_raw)?;
                let points = plot::sample_parametric_3d(&fx, &fy, &fz, &var, t_min, t_max);
                if points.len() < 2 {
                    return Err("parametric_plot3d: no finite curve values in the range".to_string());
                }
                let data = Plot3DData {
                    title: format!("({}, {}, {})", plain(&fx_raw), plain(&fy_raw), plain(&fz_raw)),
                    x_min: 0.0,
                    x_max: 0.0,
                    y_min: 0.0,
                    y_max: 0.0,
                    z_min: 0.0,
                    z_max: 0.0,
                    meshes: Vec::new(),
                    curves: vec![Curve3D {
                        label: "space curve".to_string(),
                        points,
                    }],
                    points: Vec::new(),
                };
                self.finalize_plot_3d(data)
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

fn collect_free_symbols(e: &Expr, out: &mut Vec<String>) {
    match e {
        Expr::Sym(s) => {
            if !matches!(
                s.as_str(),
                "%pi" | "pi" | "%e" | "%i" | "e" | "i" | "I" | "inf" | "minf" | "und"
            ) && !out.contains(s)
            {
                out.push(s.clone());
            }
        }
        Expr::Add(items) | Expr::Mul(items) | Expr::List(items) => {
            for item in items {
                collect_free_symbols(item, out);
            }
        }
        Expr::Pow(a, b) | Expr::Eq(a, b) | Expr::Dot(a, b) => {
            collect_free_symbols(a, out);
            collect_free_symbols(b, out);
        }
        Expr::Call(_, args) => {
            for arg in args {
                collect_free_symbols(arg, out);
            }
        }
        Expr::Matrix(rows) => {
            for row in rows {
                for cell in row {
                    collect_free_symbols(cell, out);
                }
            }
        }
        Expr::Assign(_, rhs) | Expr::FuncDef(_, _, rhs) => collect_free_symbols(rhs, out),
        Expr::Num(_, _) | Expr::Float(_) => {}
    }
}

fn clean_complex_expr(value: crate::complex::C64) -> Expr {
    let scale = value.re.abs().max(value.im.abs()).max(1.0);
    let re = if value.re.abs() < 1e-12 * scale { 0.0 } else { value.re };
    let im = if value.im.abs() < 1e-12 * scale { 0.0 } else { value.im };
    crate::complex::complex_to_expr(crate::complex::C64::new(re, im))
}

fn plot_dimension(spec: &PlotSpec) -> u8 {
    match spec {
        PlotSpec::Plot2D(_) => 2,
        PlotSpec::Plot3D(_) => 3,
    }
}

fn merge_same_dimension_plots(outputs: Vec<EvalOutput>) -> Vec<EvalOutput> {
    let mut merged: Vec<EvalOutput> = Vec::with_capacity(outputs.len());
    for mut output in outputs {
        if let Some(plot) = output.plot.take() {
            let dimension = plot_dimension(&plot);
            let density_plot = matches!(&plot, PlotSpec::Plot2D(data) if data.density.is_some());
            let target = if density_plot {
                None
            } else {
                merged.iter_mut().find(|existing| {
                    existing.plot.as_ref().is_some_and(|spec| {
                        plot_dimension(spec) == dimension
                            && !matches!(spec, PlotSpec::Plot2D(data) if data.density.is_some())
                    })
                })
            };
            if let Some(existing) = target {
                if let Some(spec) = existing.plot.as_mut() {
                    let _ = spec.merge(plot);
                    let (kind, text) = match spec {
                        PlotSpec::Plot2D(data) => {
                            ("plot2d", format!("[2D plot: {}]", data.title))
                        }
                        PlotSpec::Plot3D(data) => {
                            ("plot3d", format!("[3D plot: {}]", data.title))
                        }
                    };
                    existing.kind = kind.to_string();
                    existing.text = text;
                }
                continue;
            }
            output.plot = Some(plot);
        }
        merged.push(output);
    }
    merged
}

fn ode_contains_marker(e: &Expr, dep: &str) -> bool {
    match e {
        Expr::Sym(name) => name == dep,
        Expr::Call(name, args) => {
            name.eq_ignore_ascii_case("diff")
                || name == dep
                || args.iter().any(|arg| ode_contains_marker(arg, dep))
        }
        Expr::Add(items) | Expr::Mul(items) => {
            items.iter().any(|item| ode_contains_marker(item, dep))
        }
        Expr::Pow(a, b) | Expr::Dot(a, b) => {
            ode_contains_marker(a, dep) || ode_contains_marker(b, dep)
        }
        Expr::List(items) => items.iter().any(|item| ode_contains_marker(item, dep)),
        Expr::Matrix(rows) => rows
            .iter()
            .any(|row| row.iter().any(|cell| ode_contains_marker(cell, dep))),
        Expr::Eq(a, b) => ode_contains_marker(a, dep) || ode_contains_marker(b, dep),
        Expr::Assign(_, rhs) | Expr::FuncDef(_, _, rhs) => ode_contains_marker(rhs, dep),
        _ => false,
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

fn matrix_rank(rows: &[Vec<Expr>]) -> Result<i128, String> {
    if rows.is_empty() {
        return Ok(0);
    }
    let cols = rows[0].len();
    if rows.iter().any(|row| row.len() != cols) {
        return Err("rank: matrix must be rectangular".to_string());
    }
    let mut a = rows.to_vec();
    let mut rank = 0i128;
    let mut pivot_row = 0usize;
    for col in 0..cols {
        if pivot_row >= a.len() {
            break;
        }
        let Some(found) = (pivot_row..a.len()).find(|&r| !a[r][col].is_zero()) else {
            continue;
        };
        a.swap(pivot_row, found);
        let pivot = a[pivot_row][col].clone();
        for r in (pivot_row + 1)..a.len() {
            if a[r][col].is_zero() {
                continue;
            }
            let factor = simplify_mul(vec![
                a[r][col].clone(),
                simplify_pow(pivot.clone(), num(-1)),
            ]);
            for c in col..cols {
                let subtract = simplify_mul(vec![factor.clone(), a[pivot_row][c].clone()]);
                a[r][c] = simplify_add(vec![
                    a[r][c].clone(),
                    simplify_mul(vec![num(-1), subtract]),
                ]);
            }
        }
        rank += 1;
        pivot_row += 1;
    }
    Ok(rank)
}

fn matrix_charpoly(rows: &[Vec<Expr>], var: &str) -> Result<Expr, String> {
    let n = rows.len();
    if n == 0 || rows.iter().any(|row| row.len() != n) {
        return Err("charpoly: expected a square matrix".to_string());
    }
    let lambda = sym(var);
    let mut shifted = rows.to_vec();
    for (i, row) in shifted.iter_mut().enumerate() {
        row[i] = simplify_add(vec![
            row[i].clone(),
            simplify_mul(vec![num(-1), lambda.clone()]),
        ]);
    }
    matrix_determinant(&shifted)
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
