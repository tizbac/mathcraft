//! Exact resultant-based solving for two-variable polynomial systems.

use std::collections::BTreeMap;

use crate::ast::{Expr, norm_rat, num, rat, sym};
use crate::calculus::solve;
use crate::simplify::{expand, simplify, simplify_add, simplify_mul, simplify_pow};

type R = (i128, i128);

fn r_add(a: R, b: R) -> R {
    norm_rat(a.0 * b.1 + b.0 * a.1, a.1 * b.1)
}

fn r_sub(a: R, b: R) -> R {
    norm_rat(a.0 * b.1 - b.0 * a.1, a.1 * b.1)
}

fn r_mul(a: R, b: R) -> R {
    norm_rat(a.0 * b.0, a.1 * b.1)
}

fn r_zero(a: R) -> bool {
    a.0 == 0
}

fn rat_expr(value: R) -> Expr {
    rat(value.0, value.1)
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
struct Poly1 {
    coeffs: Vec<R>,
}

impl Poly1 {
    fn zero() -> Self {
        Poly1 { coeffs: Vec::new() }
    }

    fn one() -> Self {
        Poly1 {
            coeffs: vec![(1, 1)],
        }
    }

    fn trimmed(mut self) -> Self {
        while self.coeffs.last().is_some_and(|c| r_zero(*c)) {
            self.coeffs.pop();
        }
        self
    }

    fn is_zero(&self) -> bool {
        self.coeffs.is_empty()
    }
    fn monic(self) -> Self {
        let Some(&lead) = self.coeffs.last() else {
            return self;
        };
        if lead == (1, 1) || lead.0 == 0 {
            return self;
        }
        Poly1 {
            coeffs: self
                .coeffs
                .iter()
                .map(|&coefficient| {
                    norm_rat(coefficient.0 * lead.1, coefficient.1 * lead.0)
                })
                .collect(),
        }
        .trimmed()
    }

    fn add(&self, other: &Self) -> Self {
        let len = self.coeffs.len().max(other.coeffs.len());
        let mut out = Vec::with_capacity(len);
        for i in 0..len {
            let a = self.coeffs.get(i).copied().unwrap_or((0, 1));
            let b = other.coeffs.get(i).copied().unwrap_or((0, 1));
            out.push(r_add(a, b));
        }
        Poly1 { coeffs: out }.trimmed()
    }

    fn sub(&self, other: &Self) -> Self {
        let len = self.coeffs.len().max(other.coeffs.len());
        let mut out = Vec::with_capacity(len);
        for i in 0..len {
            let a = self.coeffs.get(i).copied().unwrap_or((0, 1));
            let b = other.coeffs.get(i).copied().unwrap_or((0, 1));
            out.push(r_sub(a, b));
        }
        Poly1 { coeffs: out }.trimmed()
    }

    fn mul(&self, other: &Self) -> Self {
        if self.is_zero() || other.is_zero() {
            return Poly1::zero();
        }
        let mut out = vec![(0, 1); self.coeffs.len() + other.coeffs.len() - 1];
        for (i, a) in self.coeffs.iter().enumerate() {
            for (j, b) in other.coeffs.iter().enumerate() {
                out[i + j] = r_add(out[i + j], r_mul(*a, *b));
            }
        }
        Poly1 { coeffs: out }.trimmed()
    }

    fn div_rem(&self, divisor: &Self) -> Option<(Self, Self)> {
        if divisor.is_zero() {
            return None;
        }
        let divisor_degree = divisor.coeffs.len() - 1;
        let divisor_lead = *divisor.coeffs.last()?;
        let mut remainder = self.clone();
        let mut quotient = Vec::<R>::new();
        while !remainder.is_zero() && remainder.coeffs.len() >= divisor.coeffs.len() {
            let degree = remainder.coeffs.len() - 1;
            let shift = degree - divisor_degree;
            let lead = *remainder.coeffs.last()?;
            if divisor_lead.0 == 0 || lead.1 == 0 || divisor_lead.1 == 0 {
                return None;
            }
            let coefficient = norm_rat(lead.0 * divisor_lead.1, lead.1 * divisor_lead.0);
            if quotient.len() <= shift {
                quotient.resize(shift + 1, (0, 1));
            }
            quotient[shift] = r_add(quotient[shift], coefficient);
            for (index, &divisor_coefficient) in divisor.coeffs.iter().enumerate() {
                let target = index + shift;
                let subtract = r_mul(coefficient, divisor_coefficient);
                remainder.coeffs[target] = r_sub(remainder.coeffs[target], subtract);
            }
            remainder = remainder.trimmed();
        }
        Some((Poly1 { coeffs: quotient }.trimmed(), remainder))
    }

    fn derivative(&self) -> Self {
        if self.coeffs.len() <= 1 {
            return Poly1::zero();
        }
        let mut out = Vec::with_capacity(self.coeffs.len() - 1);
        for (degree, &coefficient) in self.coeffs.iter().enumerate().skip(1) {
            out.push(r_mul(coefficient, (degree as i128, 1)));
        }
        Poly1 { coeffs: out }.trimmed()
    }

    fn to_expr(&self, var: &str) -> Expr {
        let mut terms = Vec::new();
        for (degree, coeff) in self.coeffs.iter().enumerate() {
            if r_zero(*coeff) {
                continue;
            }
            let c = rat_expr(*coeff);
            let term = if degree == 0 {
                c
            } else {
                let x = sym(var);
                let power = if degree == 1 {
                    x
                } else {
                    simplify_pow(x, num(degree as i128))
                };
                simplify_mul(vec![c, power])
            };
            terms.push(term);
        }
        if terms.is_empty() {
            num(0)
        } else {
            simplify_add(terms)
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
struct BivPoly {
    terms: BTreeMap<(usize, usize), R>,
}

impl BivPoly {
    fn from_expr(e: &Expr, x: &str, y: &str) -> Option<Self> {
        match e {
            Expr::Num(n, d) if *d != 0 => {
                let mut p = BivPoly::default();
                p.terms.insert((0, 0), norm_rat(*n, *d));
                Some(p)
            }
            Expr::Sym(name) if name == x => {
                let mut p = BivPoly::default();
                p.terms.insert((1, 0), (1, 1));
                Some(p)
            }
            Expr::Sym(name) if name == y => {
                let mut p = BivPoly::default();
                p.terms.insert((0, 1), (1, 1));
                Some(p)
            }
            Expr::Add(items) => {
                let mut out = BivPoly::default();
                for item in items {
                    out = out.add(&BivPoly::from_expr(item, x, y)?);
                }
                Some(out)
            }
            Expr::Mul(items) => {
                let mut out = BivPoly {
                    terms: [((0, 0), (1, 1))].into_iter().collect(),
                };
                for item in items {
                    out = out.mul(&BivPoly::from_expr(item, x, y)?);
                }
                Some(out)
            }
            Expr::Pow(base, exponent) => {
                let power = exponent.as_int()?;
                if power < 0 || power > 16 {
                    return None;
                }
                let base_poly = BivPoly::from_expr(base, x, y)?;
                let mut out = BivPoly {
                    terms: [((0, 0), (1, 1))].into_iter().collect(),
                };
                for _ in 0..power {
                    out = out.mul(&base_poly);
                }
                Some(out)
            }
            _ => {
                let _ = (expand(e), simplify(e));
                None
            }
        }
    }

    fn add(&self, other: &Self) -> Self {
        let mut out = self.clone();
        for (&key, &value) in &other.terms {
            let next = r_add(out.terms.get(&key).copied().unwrap_or((0, 1)), value);
            if r_zero(next) {
                out.terms.remove(&key);
            } else {
                out.terms.insert(key, next);
            }
        }
        out
    }

    fn mul(&self, other: &Self) -> Self {
        let mut out = BivPoly::default();
        for (&(ax, ay), &ac) in &self.terms {
            for (&(bx, by), &bc) in &other.terms {
                let key = (ax + bx, ay + by);
                let next = r_add(
                    out.terms.get(&key).copied().unwrap_or((0, 1)),
                    r_mul(ac, bc),
                );
                if r_zero(next) {
                    out.terms.remove(&key);
                } else {
                    out.terms.insert(key, next);
                }
            }
        }
        out
    }

    fn is_zero(&self) -> bool {
        self.terms.is_empty()
    }

    fn degree_y(&self) -> usize {
        self.terms.keys().map(|(_, y)| *y).max().unwrap_or(0)
    }

    fn coeff_y_as_poly1(&self, y_degree: usize) -> Poly1 {
        let mut coeffs: Vec<R> = Vec::new();
        for (&(x_degree, y), &value) in &self.terms {
            if y != y_degree {
                continue;
            }
            if coeffs.len() <= x_degree {
                coeffs.resize(x_degree + 1, (0, 1));
            }
            coeffs[x_degree] = r_add(coeffs[x_degree], value);
        }
        Poly1 { coeffs }.trimmed()
    }
}

fn det_poly(matrix: Vec<Vec<Poly1>>) -> Poly1 {
    let n = matrix.len();
    if n == 0 {
        return Poly1::one();
    }
    if n == 1 {
        return matrix[0][0].clone();
    }
    let mut total = Poly1::zero();
    for col in 0..n {
        if matrix[0][col].is_zero() {
            continue;
        }
        let minor: Vec<Vec<Poly1>> = matrix[1..]
            .iter()
            .map(|row| {
                row.iter()
                    .enumerate()
                    .filter(|(index, _)| *index != col)
                    .map(|(_, value)| value.clone())
                    .collect()
            })
            .collect();
        let term = matrix[0][col].mul(&det_poly(minor));
        total = if col % 2 == 0 {
            total.add(&term)
        } else {
            total.sub(&term)
        };
    }
    total
}

fn poly_gcd(mut a: Poly1, mut b: Poly1) -> Poly1 {
    while !b.is_zero() {
        let Some((_, remainder)) = a.div_rem(&b) else {
            break;
        };
        a = b;
        b = remainder;
    }
    a
}

fn squarefree_part(poly: &Poly1) -> Poly1 {
    if poly.coeffs.len() <= 2 {
        return poly.clone();
    }
    let derivative = poly.derivative();
    if derivative.is_zero() {
        return poly.clone();
    }
    let gcd = poly_gcd(poly.clone(), derivative);
    if gcd.coeffs.len() <= 1 {
        return poly.clone();
    }
    match poly.div_rem(&gcd) {
        Some((quotient, _)) if !quotient.is_zero() => quotient.monic(),
        _ => poly.clone().monic(),
    }
}

fn resultant_in_y(f: &BivPoly, g: &BivPoly) -> Option<Poly1> {
    let m = f.degree_y();
    let n = g.degree_y();
    if m == 0 || n == 0 {
        return None;
    }
    let f_desc: Vec<Poly1> = (0..=m).rev().map(|j| f.coeff_y_as_poly1(j)).collect();
    let g_desc: Vec<Poly1> = (0..=n).rev().map(|j| g.coeff_y_as_poly1(j)).collect();
    let size = m + n;
    let mut matrix = vec![vec![Poly1::zero(); size]; size];
    for i in 0..n {
        for j in 0..=m {
            matrix[i][i + j] = f_desc[j].clone();
        }
    }
    for i in 0..m {
        for j in 0..=n {
            matrix[n + i][i + j] = g_desc[j].clone();
        }
    }
    let determinant = det_poly(matrix);
    if determinant.is_zero() {
        None
    } else {
        Some(determinant)
    }
}

fn solve_univariate(expression: &Expr, var: &str) -> Result<Vec<Expr>, String> {
    let solved = solve(expression, var)?;
    let roots = match solved {
        Expr::List(items) => items
            .into_iter()
            .map(|item| match item {
                Expr::Eq(_, rhs) => simplify(&rhs),
                other => simplify(&other),
            })
            .collect(),
        other => vec![simplify(&other)],
    };
    Ok(roots)
}

fn verify_solution(equations: &[Expr], assignments: &[(String, Expr)]) -> bool {
    for equation in equations {
        let mut value = equation.clone();
        for (name, replacement) in assignments {
            value = crate::calculus::substitute_expr(&value, &sym(name), replacement);
        }
        let check = simplify(&expand(&value));
        if !check.is_zero() {
            return false;
        }
    }
    true
}

fn solve_orientation(
    equations: &[Expr],
    f_expr: &Expr,
    g_expr: &Expr,
    f_poly: &BivPoly,
    g_poly: &BivPoly,
    keep: &str,
    eliminate: &str,
    var_a: &str,
    var_b: &str,
) -> Result<Vec<Vec<(String, Expr)>>, String> {
    let mut solutions = Vec::<Vec<(String, Expr)>>::new();
    let mut add_solution = |keep_value: Expr, eliminate_value: Expr| {
        let (a_value, b_value) = if keep == var_a {
            (keep_value, eliminate_value)
        } else {
            (eliminate_value, keep_value)
        };
        let assignments = vec![
            (var_a.to_string(), simplify(&a_value)),
            (var_b.to_string(), simplify(&b_value)),
        ];
        if verify_solution(equations, &assignments)
            && !solutions.iter().any(|existing| {
                existing.len() == assignments.len()
                    && existing.iter().zip(&assignments).all(|(lhs, rhs)| {
                        lhs.0 == rhs.0 && lhs.1 == rhs.1
                    })
            })
        {
            solutions.push(assignments);
        }
    };

    // Triangular cases: one equation has no occurrence of the eliminated variable.
    let f_has_eliminate = f_expr.contains_var(eliminate);
    let g_has_eliminate = g_expr.contains_var(eliminate);
    if !f_has_eliminate || !g_has_eliminate {
        let single = if !f_has_eliminate { f_expr } else { g_expr };
        let other = if !f_has_eliminate { g_expr } else { f_expr };
        let keep_roots = solve_univariate(single, keep)?;
        for root in keep_roots {
            let substituted = simplify(&expand(&crate::calculus::substitute_expr(
                other,
                &sym(keep),
                &root,
            )));
            if substituted.is_zero() {
                continue;
            }
            if !substituted.contains_var(eliminate) {
                continue;
            }
            if let Ok(eliminate_roots) = solve_univariate(&substituted, eliminate) {
                for eliminate_root in eliminate_roots {
                    add_solution(root.clone(), eliminate_root);
                }
            }
        }
        return Ok(solutions);
    }

    let resultant_poly = resultant_in_y(f_poly, g_poly).or_else(|| {
        // The resultant is symmetric up to sign; retry after swapping the two equations.
        resultant_in_y(g_poly, f_poly)
    });
    let Some(resultant_poly) = resultant_poly else {
        return Err(
            "solve: equations have a common factor or lead to infinitely many solutions"
                .to_string(),
        );
    };
    let resultant_expr = squarefree_part(&resultant_poly).to_expr(keep);
    let keep_roots = solve_univariate(&resultant_expr, keep)?;
    for keep_root in keep_roots {
        let f_sub = simplify(&expand(&crate::calculus::substitute_expr(
            f_expr,
            &sym(keep),
            &keep_root,
        )));
        let g_sub = simplify(&expand(&crate::calculus::substitute_expr(
            g_expr,
            &sym(keep),
            &keep_root,
        )));
        let candidates: Vec<Expr> = [f_sub, g_sub]
            .into_iter()
            .filter(|candidate| !candidate.is_zero())
            .collect();
        let mut solved = Vec::new();
        for candidate in &candidates {
            if !candidate.contains_var(eliminate) {
                continue;
            }
            if let Ok(roots) = solve_univariate(candidate, eliminate) {
                for root in roots {
                    if !solved.iter().any(|existing: &Expr| existing == &root) {
                        solved.push(root);
                    }
                }
                if !solved.is_empty() {
                    break;
                }
            }
        }
        for eliminate_root in solved {
            add_solution(keep_root.clone(), eliminate_root);
        }
    }
    Ok(solutions)
}

/// Solve two polynomial equations in two variables with rational coefficients.
///
/// Returns assignments in the order `[var_a, var_b]` for every verified solution.
pub fn solve_two_variable_system(
    fields: &[Expr],
    var_a: &str,
    var_b: &str,
) -> Result<Vec<Vec<(String, Expr)>>, String> {
    if fields.len() < 2 {
        return Err("solve: expected at least two equations".to_string());
    }
    let f_expr = &fields[0];
    let g_expr = &fields[1];
    if !f_expr.contains_var(var_a)
        && !f_expr.contains_var(var_b)
        && !g_expr.contains_var(var_a)
        && !g_expr.contains_var(var_b)
    {
        return Ok(Vec::new());
    }
    let f_poly = BivPoly::from_expr(f_expr, var_a, var_b)
        .ok_or_else(|| "solve: nonlinear systems require polynomial equations with rational coefficients".to_string())?;
    let g_poly = BivPoly::from_expr(g_expr, var_a, var_b)
        .ok_or_else(|| "solve: nonlinear systems require polynomial equations with rational coefficients".to_string())?;
    if f_poly.is_zero() || g_poly.is_zero() {
        return Err("solve: zero equation in nonlinear system".to_string());
    }

    let first = solve_orientation(
        fields, f_expr, g_expr, &f_poly, &g_poly, var_a, var_b, var_a, var_b,
    );
    let second = solve_orientation(
        fields, f_expr, g_expr, &f_poly, &g_poly, var_b, var_a, var_a, var_b,
    );
    let mut solutions = match (first, second) {
        (Ok(mut a), Ok(b)) => {
            for solution in b {
                if !a.contains(&solution) {
                    a.push(solution);
                }
            }
            a
        }
        (Ok(a), Err(_)) => a,
        (Err(_), Ok(b)) => b,
        (Err(first_error), Err(second_error)) => {
            return Err(format!("{first_error}; {second_error}"));
        }
    };
    solutions.sort_by(|a, b| {
        let key = |solution: &Vec<(String, Expr)>| {
            solution
                .iter()
                .map(|(_, value)| crate::format::plain(value))
                .collect::<Vec<_>>()
                .join(",")
        };
        key(a).cmp(&key(b))
    });
    Ok(solutions)
}
