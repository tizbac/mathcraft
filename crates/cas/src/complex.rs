//! Complex numbers, complex-valued evaluation, exact Gaussian arithmetic and
//! complex-analysis helpers.

use crate::ast::{Expr, call, flo, num, rat, sym};
use crate::simplify::{simplify, simplify_add, simplify_call, simplify_mul, simplify_pow};

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct C64 {
    pub re: f64,
    pub im: f64,
}

impl C64 {
    pub const fn new(re: f64, im: f64) -> Self {
        Self { re, im }
    }
    pub const fn real(re: f64) -> Self {
        Self { re, im: 0.0 }
    }
    pub const fn imag(im: f64) -> Self {
        Self { re: 0.0, im }
    }
    pub const fn zero() -> Self {
        Self { re: 0.0, im: 0.0 }
    }
    pub const fn one() -> Self {
        Self { re: 1.0, im: 0.0 }
    }
    pub fn is_finite(self) -> bool {
        self.re.is_finite() && self.im.is_finite()
    }
    pub fn abs(self) -> f64 {
        self.re.hypot(self.im)
    }
    pub fn arg(self) -> f64 {
        self.im.atan2(self.re)
    }
    pub fn conj(self) -> Self {
        Self::new(self.re, -self.im)
    }
    pub fn add(self, other: Self) -> Self {
        Self::new(self.re + other.re, self.im + other.im)
    }
    pub fn sub(self, other: Self) -> Self {
        Self::new(self.re - other.re, self.im - other.im)
    }
    pub fn neg(self) -> Self {
        Self::new(-self.re, -self.im)
    }
    pub fn mul(self, other: Self) -> Self {
        Self::new(
            self.re * other.re - self.im * other.im,
            self.re * other.im + self.im * other.re,
        )
    }
    pub fn scale(self, k: f64) -> Self {
        Self::new(self.re * k, self.im * k)
    }
    pub fn div(self, other: Self) -> Option<Self> {
        let den = other.re * other.re + other.im * other.im;
        if den == 0.0 || !den.is_finite() {
            return None;
        }
        let v = Self::new(
            (self.re * other.re + self.im * other.im) / den,
            (self.im * other.re - self.re * other.im) / den,
        );
        v.is_finite().then_some(v)
    }
    pub fn exp(self) -> Option<Self> {
        let e = self.re.exp();
        let v = Self::new(e * self.im.cos(), e * self.im.sin());
        v.is_finite().then_some(v)
    }
    pub fn log(self) -> Option<Self> {
        if self.re == 0.0 && self.im == 0.0 {
            return None;
        }
        let v = Self::new(self.abs().ln(), self.arg());
        v.is_finite().then_some(v)
    }
    pub fn sqrt(self) -> Option<Self> {
        if self.re == 0.0 && self.im == 0.0 {
            return Some(Self::zero());
        }
        let r = self.abs();
        let re = ((r + self.re) * 0.5).max(0.0).sqrt();
        let im = ((r - self.re) * 0.5).max(0.0).sqrt() * if self.im < 0.0 { -1.0 } else { 1.0 };
        let v = Self::new(re, im);
        v.is_finite().then_some(v)
    }
    pub fn pow(self, exp: Self) -> Option<Self> {
        if exp.im == 0.0 {
            if exp.re == 0.0 {
                return Some(Self::one());
            }
            if exp.re.fract() == 0.0 && exp.re.abs() <= 64.0 {
                let mut n = exp.re as i64;
                let negative = n < 0;
                if negative {
                    n = -n;
                }
                let mut base = self;
                let mut acc = Self::one();
                while n > 0 {
                    if n & 1 == 1 {
                        acc = acc.mul(base);
                    }
                    base = base.mul(base);
                    n >>= 1;
                }
                return if negative { Self::one().div(acc) } else { acc.is_finite().then_some(acc) };
            }
        }
        if self.re == 0.0 && self.im == 0.0 {
            if exp.re > 0.0 {
                return Some(Self::zero());
            }
            return None;
        }
        let log = self.log()?;
        exp.mul(log).exp()
    }
    pub fn sin(self) -> Option<Self> {
        let v = Self::new(
            self.re.sin() * self.im.cosh(),
            self.re.cos() * self.im.sinh(),
        );
        v.is_finite().then_some(v)
    }
    pub fn cos(self) -> Option<Self> {
        let v = Self::new(
            self.re.cos() * self.im.cosh(),
            -self.re.sin() * self.im.sinh(),
        );
        v.is_finite().then_some(v)
    }
    pub fn tan(self) -> Option<Self> {
        let s = self.sin()?;
        let c = self.cos()?;
        s.div(c)
    }
    pub fn sinh(self) -> Option<Self> {
        let v = Self::new(
            self.re.sinh() * self.im.cos(),
            self.re.cosh() * self.im.sin(),
        );
        v.is_finite().then_some(v)
    }
    pub fn cosh(self) -> Option<Self> {
        let v = Self::new(
            self.re.cosh() * self.im.cos(),
            self.re.sinh() * self.im.sin(),
        );
        v.is_finite().then_some(v)
    }
    pub fn tanh(self) -> Option<Self> {
        let s = self.sinh()?;
        let c = self.cosh()?;
        s.div(c)
    }
    pub fn asin(self) -> Option<Self> {
        let i = Self::imag(1.0);
        let one = Self::one();
        let z2 = self.mul(self);
        let root = one.sub(z2).sqrt()?;
        let inside = i.mul(self).add(root);
        let log = inside.log()?;
        Some(log.mul(i).neg())
    }
    pub fn acos(self) -> Option<Self> {
        let half_pi = std::f64::consts::FRAC_PI_2;
        Some(Self::real(half_pi).sub(self.asin()?))
    }
    pub fn atan(self) -> Option<Self> {
        let i = Self::imag(1.0);
        let one = Self::one();
        let left = one.sub(i.mul(self)).log()?;
        let right = one.add(i.mul(self)).log()?;
        let diff = left.sub(right);
        Some(i.mul(diff).scale(0.5))
    }
}

pub fn complex_to_expr(c: C64) -> Expr {
    if c.im == 0.0 {
        return flo(c.re);
    }
    let imag = Expr::Mul(vec![flo(c.im), sym("%i")]);
    if c.re == 0.0 {
        imag
    } else {
        Expr::Add(vec![flo(c.re), imag])
    }
}

pub fn eval_complex(expr: &Expr, vars: &[(&str, C64)]) -> Option<C64> {
    let v = match expr {
        Expr::Num(n, d) if *d != 0 => C64::real(*n as f64 / *d as f64),
        Expr::Float(v) => C64::real(*v),
        Expr::Sym(name) => {
            if let Some((_, value)) = vars.iter().find(|(key, _)| *key == name.as_str()) {
                *value
            } else {
                match name.as_str() {
                    "%i" | "i" | "I" => C64::imag(1.0),
                    "%pi" | "pi" => C64::real(std::f64::consts::PI),
                    "%e" | "e" => C64::real(std::f64::consts::E),
                    _ => return None,
                }
            }
        }
        Expr::Add(items) => {
            let mut sum = C64::zero();
            for item in items {
                sum = sum.add(eval_complex(item, vars)?);
            }
            sum
        }
        Expr::Mul(items) => {
            let mut prod = C64::one();
            for item in items {
                prod = prod.mul(eval_complex(item, vars)?);
            }
            prod
        }
        Expr::Pow(base, exp) => {
            let b = eval_complex(base, vars)?;
            let e = eval_complex(exp, vars)?;
            b.pow(e)?
        }
        Expr::Call(name, args) => {
            let lname = name.to_ascii_lowercase();
            if args.len() == 2 && (lname == "atan2" || lname == "carg") {
                let y = eval_complex(&args[0], vars)?;
                let x = eval_complex(&args[1], vars)?;
                if y.im != 0.0 || x.im != 0.0 {
                    return None;
                }
                return Some(C64::real(y.re.atan2(x.re)));
            }
            if args.len() != 1 {
                return None;
            }
            let z = eval_complex(&args[0], vars)?;
            match lname.as_str() {
                "re" | "real" => C64::real(z.re),
                "im" | "imag" => C64::real(z.im),
                "abs" | "modulus" => C64::real(z.abs()),
                "arg" | "carg" | "principal_arg" | "argument" => C64::real(z.arg()),
                "conj" | "conjugate" => z.conj(),
                "exp" => z.exp()?,
                "log" | "ln" => z.log()?,
                "sqrt" => z.sqrt()?,
                "sin" => z.sin()?,
                "cos" => z.cos()?,
                "tan" => z.tan()?,
                "sinh" => z.sinh()?,
                "cosh" => z.cosh()?,
                "tanh" => z.tanh()?,
                "asin" | "arcsin" => z.asin()?,
                "acos" | "arccos" => z.acos()?,
                "atan" | "arctan" => z.atan()?,
                "floor" if z.im == 0.0 => C64::real(z.re.floor()),
                "ceiling" | "ceil" if z.im == 0.0 => C64::real(z.re.ceil()),
                "round" if z.im == 0.0 => C64::real(z.re.round()),
                _ => return None,
            }
        }
        _ => return None,
    };
    v.is_finite().then_some(v)
}

// ---------------------------------------------------------------------------
// Exact Gaussian rational arithmetic

pub type Q = (i128, i128);

fn q_add(a: Q, b: Q) -> Option<Q> {
    Some(crate::ast::norm_rat(
        a.0.checked_mul(b.1)?.checked_add(b.0.checked_mul(a.1)?)?,
        a.1.checked_mul(b.1)?,
    ))
}
fn q_mul(a: Q, b: Q) -> Option<Q> {
    Some(crate::ast::norm_rat(
        a.0.checked_mul(b.0)?,
        a.1.checked_mul(b.1)?,
    ))
}

pub fn gaussian(e: &Expr) -> Option<(Q, Q)> {
    match e {
        Expr::Num(n, d) if *d != 0 => Some((crate::ast::norm_rat(*n, *d), (0, 1))),
        Expr::Sym(s) if s == "%i" => Some(((0, 1), (1, 1))),
        Expr::Add(items) => {
            let mut acc = ((0, 1), (0, 1));
            for item in items {
                let v = gaussian(item)?;
                acc = (q_add(acc.0, v.0)?, q_add(acc.1, v.1)?);
            }
            Some(acc)
        }
        Expr::Mul(items) => {
            let mut acc = ((1, 1), (0, 1));
            for item in items {
                let b = gaussian(item)?;
                let re = q_add(q_mul(acc.0, b.0)?, q_mul((-acc.1.0, acc.1.1), b.1)?)?;
                let im = q_add(q_mul(acc.0, b.1)?, q_mul(acc.1, b.0)?)?;
                acc = (re, im);
            }
            Some(acc)
        }
        Expr::Pow(base, exp) => {
            let n = exp.as_int()?;
            if n.abs() > 64 {
                return None;
            }
            let b = gaussian(base)?;
            gaussian_pow(b, n)
        }
        _ => None,
    }
}

pub fn gaussian_pow(base: (Q, Q), exp: i128) -> Option<(Q, Q)> {
    if exp == 0 {
        return Some(((1, 1), (0, 1)));
    }
    let mut n = exp.abs();
    let mut b = base;
    let mut acc = ((1, 1), (0, 1));
    while n > 0 {
        if n & 1 == 1 {
            let re = q_add(q_mul(acc.0, b.0)?, q_mul((-acc.1.0, acc.1.1), b.1)?)?;
            let im = q_add(q_mul(acc.0, b.1)?, q_mul(acc.1, b.0)?)?;
            acc = (re, im);
        }
        let re = q_add(q_mul(b.0, b.0)?, q_mul((-b.1.0, b.1.1), b.1)?)?;
        let im = q_mul((2, 1), q_mul(b.0, b.1)?)?;
        b = (re, im);
        n >>= 1;
    }
    if exp < 0 {
        let norm = q_add(q_mul(acc.0, acc.0)?, q_mul(acc.1, acc.1)?)?;
        if norm.0 == 0 {
            return None;
        }
        let re = q_mul(acc.0, (norm.1, norm.0))?;
        let im = q_mul((-acc.1.0, acc.1.1), (norm.1, norm.0))?;
        return Some((re, im));
    }
    Some(acc)
}

pub fn gaussian_expr(value: (Q, Q)) -> Expr {
    let (a, b) = value;
    let real = if a.0 != 0 { Some(rat(a.0, a.1)) } else { None };
    let imag = if b.0 != 0 {
        let bi = if b == (1, 1) {
            sym("%i")
        } else if b == (-1, 1) {
            Expr::Mul(vec![num(-1), sym("%i")])
        } else {
            Expr::Mul(vec![rat(b.0, b.1), sym("%i")])
        };
        Some(bi)
    } else {
        None
    };
    match (real, imag) {
        (None, None) => num(0),
        (Some(r), None) => r,
        (None, Some(i)) => i,
        (Some(r), Some(i)) => Expr::Add(vec![r, i]),
    }
}

pub fn gaussian_mul(a: (Q, Q), b: (Q, Q)) -> Option<(Q, Q)> {
    let re = q_add(q_mul(a.0, b.0)?, q_mul((-a.1.0, a.1.1), b.1)?)?;
    let im = q_add(q_mul(a.0, b.1)?, q_mul(a.1, b.0)?)?;
    Some((re, im))
}

// ---------------------------------------------------------------------------
// Symbolic separation into real and imaginary parts (symbols treated as real)

fn z() -> Expr {
    num(0)
}
fn o() -> Expr {
    num(1)
}
fn pair_add((a, b): (Expr, Expr), (c, d): (Expr, Expr)) -> (Expr, Expr) {
    (simplify_add(vec![a, c]), simplify_add(vec![b, d]))
}
fn pair_mul((a, b): (Expr, Expr), (c, d): (Expr, Expr)) -> (Expr, Expr) {
    let ac = simplify_mul(vec![a.clone(), c.clone()]);
    let bd = simplify_mul(vec![b.clone(), d.clone()]);
    let ad = simplify_mul(vec![a, d]);
    let bc = simplify_mul(vec![b, c]);
    (
        simplify_add(vec![ac, simplify_mul(vec![num(-1), bd])]),
        simplify_add(vec![ad, bc]),
    )
}
fn pair_div((a, b): (Expr, Expr), (c, d): (Expr, Expr)) -> Option<(Expr, Expr)> {
    let norm = simplify_add(vec![
        simplify_pow(c.clone(), num(2)),
        simplify_pow(d.clone(), num(2)),
    ]);
    if norm.is_zero() {
        return None;
    }
    let inv = simplify_pow(norm, num(-1));
    let real = simplify_add(vec![
        simplify_mul(vec![a.clone(), c.clone()]),
        simplify_mul(vec![b.clone(), d.clone()]),
    ]);
    let imag = simplify_add(vec![
        simplify_mul(vec![b, c]),
        simplify_mul(vec![num(-1), a, d]),
    ]);
    Some((
        simplify_mul(vec![real, inv.clone()]),
        simplify_mul(vec![imag, inv]),
    ))
}
fn pair_pow(base: (Expr, Expr), n: i128) -> Option<(Expr, Expr)> {
    if n == 0 {
        return Some((o(), z()));
    }
    let mut k = n.abs();
    let mut b = base;
    let mut acc = (o(), z());
    while k > 0 {
        if k & 1 == 1 {
            acc = pair_mul(acc, b.clone());
        }
        b = pair_mul(b.clone(), b);
        k >>= 1;
    }
    if n < 0 {
        pair_div((o(), z()), acc)
    } else {
        Some(acc)
    }
}

pub fn split_complex_parts(e: &Expr) -> Option<(Expr, Expr)> {
    match e {
        Expr::Num(_, _) | Expr::Float(_) => Some((e.clone(), z())),
        Expr::Sym(s) if s == "%i" || s == "i" || s == "I" => Some((z(), o())),
        Expr::Sym(_) => Some((e.clone(), z())),
        Expr::Add(items) => {
            let mut acc = (z(), z());
            for item in items {
                acc = pair_add(acc, split_complex_parts(item)?);
            }
            Some(acc)
        }
        Expr::Mul(items) => {
            let mut acc = (o(), z());
            for item in items {
                acc = pair_mul(acc, split_complex_parts(item)?);
            }
            Some(acc)
        }
        Expr::Pow(base, exp) => {
            if let Expr::Sym(s) = &**base {
                if (s == "%e" || s == "e") && exp.contains_symbol("%i") {
                    let (u, v) = split_complex_parts(exp)?;
                    let eu = call("exp", vec![u]);
                    return Some((
                        simplify_mul(vec![eu.clone(), call("cos", vec![v.clone()])]),
                        simplify_mul(vec![eu, call("sin", vec![v])]),
                    ));
                }
            }
            if let Some(n) = exp.as_int() {
                return pair_pow(split_complex_parts(base)?, n);
            }
            let (a, b) = split_complex_parts(base)?;
            let (c, d) = split_complex_parts(exp)?;
            if b.is_zero() && d.is_zero() {
                Some((e.clone(), z()))
            } else {
                let _ = (a, c);
                None
            }
        }
        Expr::Call(name, args) if args.len() == 1 => {
            let lname = name.to_ascii_lowercase();
            let (u, v) = split_complex_parts(&args[0])?;
            if v.is_zero() {
                return match lname.as_str() {
                    "re" | "real" => Some((u, z())),
                    "im" | "imag" => Some((z(), z())),
                    "abs" | "modulus" => Some((u, z())),
                    "arg" | "carg" | "principal_arg" | "argument" => Some((z(), z())),
                    _ => Some((call(name, vec![u]), z())),
                };
            }
            match lname.as_str() {
                "re" | "real" => Some((u, z())),
                "im" | "imag" => Some((v, z())),
                "conj" | "conjugate" => Some((u, simplify_mul(vec![num(-1), v]))),
                "abs" | "modulus" => Some((
                    simplify_pow(
                        simplify_add(vec![
                            simplify_pow(u, num(2)),
                            simplify_pow(v, num(2)),
                        ]),
                        rat(1, 2),
                    ),
                    z(),
                )),
                "arg" | "carg" | "principal_arg" | "argument" => {
                    Some((call("atan2", vec![v, u]), z()))
                }
                "exp" => {
                    let eu = call("exp", vec![u]);
                    Some((
                        simplify_mul(vec![eu.clone(), call("cos", vec![v.clone()])]),
                        simplify_mul(vec![eu, call("sin", vec![v])]),
                    ))
                }
                "sin" => Some((
                    simplify_mul(vec![call("sin", vec![u.clone()]), call("cosh", vec![v.clone()])]),
                    simplify_mul(vec![call("cos", vec![u.clone()]), call("sinh", vec![v.clone()])]),
                )),
                "cos" => Some((
                    simplify_mul(vec![call("cos", vec![u.clone()]), call("cosh", vec![v.clone()])]),
                    simplify_mul(vec![
                        num(-1),
                        call("sin", vec![u.clone()]),
                        call("sinh", vec![v.clone()]),
                    ]),
                )),
                "sinh" => Some((
                    simplify_mul(vec![call("sinh", vec![u.clone()]), call("cos", vec![v.clone()])]),
                    simplify_mul(vec![call("cosh", vec![u.clone()]), call("sin", vec![v.clone()])]),
                )),
                "cosh" => Some((
                    simplify_mul(vec![call("cosh", vec![u.clone()]), call("cos", vec![v.clone()])]),
                    simplify_mul(vec![call("sinh", vec![u.clone()]), call("sin", vec![v.clone()])]),
                )),
                "tan" => {
                    let sn = (
                        simplify_mul(vec![call("sin", vec![u.clone()]), call("cosh", vec![v.clone()])]),
                        simplify_mul(vec![call("cos", vec![u.clone()]), call("sinh", vec![v.clone()])]),
                    );
                    let cs = (
                        simplify_mul(vec![call("cos", vec![u.clone()]), call("cosh", vec![v.clone()])]),
                        simplify_mul(vec![num(-1), call("sin", vec![u.clone()]), call("sinh", vec![v.clone()])]),
                    );
                    pair_div(sn, cs)
                }
                "tanh" => {
                    let sn = (
                        simplify_mul(vec![call("sinh", vec![u.clone()]), call("cos", vec![v.clone()])]),
                        simplify_mul(vec![call("cosh", vec![u.clone()]), call("sin", vec![v.clone()])]),
                    );
                    let cs = (
                        simplify_mul(vec![call("cosh", vec![u.clone()]), call("cos", vec![v.clone()])]),
                        simplify_mul(vec![call("sinh", vec![u.clone()]), call("sin", vec![v.clone()])]),
                    );
                    pair_div(sn, cs)
                }
                "log" | "ln" => Some((
                    simplify_mul(vec![
                        rat(1, 2),
                        call("log", vec![simplify_add(vec![
                            simplify_pow(u.clone(), num(2)),
                            simplify_pow(v.clone(), num(2)),
                        ])]),
                    ]),
                    call("atan2", vec![v, u]),
                )),
                _ => None,
            }
        }
        Expr::Call(name, args) if args.len() == 2 && name.eq_ignore_ascii_case("atan2") => {
            let (y, yi) = split_complex_parts(&args[0])?;
            let (x, xi) = split_complex_parts(&args[1])?;
            if yi.is_zero() && xi.is_zero() {
                Some((call("atan2", vec![y, x]), z()))
            } else {
                None
            }
        }
        _ => None,
    }
}

pub fn real_part_expr(e: &Expr) -> Expr {
    if let Expr::Float(v) = e { return flo(*v); }
    if let Some((a, _)) = gaussian(e) {
        return gaussian_expr((a, (0, 1)));
    }
    if e.contains_symbol("%i") {
        if let Some((u, _)) = split_complex_parts(e) {
            return simplify(&u);
        }
    }
    call("re", vec![e.clone()])
}

pub fn imag_part_expr(e: &Expr) -> Expr {
    if let Expr::Float(_) = e { return num(0); }
    if let Some((_, b)) = gaussian(e) {
        return gaussian_expr((b, (0, 1)));
    }
    if e.contains_symbol("%i") {
        if let Some((_, v)) = split_complex_parts(e) {
            return simplify(&v);
        }
    }
    call("im", vec![e.clone()])
}

pub fn conjugate_expr(e: &Expr) -> Expr {
    if let Expr::Float(v) = e { return flo(*v); }
    if let Some((a, b)) = gaussian(e) {
        return gaussian_expr((a, (-b.0, b.1)));
    }
    if e.contains_symbol("%i") {
        if let Some((u, v)) = split_complex_parts(e) {
            return simplify(&simplify_add(vec![
                u,
                simplify_mul(vec![num(-1), sym("%i"), v]),
            ]));
        }
    }
    match e {
        Expr::Call(name, args)
            if (name.eq_ignore_ascii_case("conj")
                || name.eq_ignore_ascii_case("conjugate"))
                && args.len() == 1 =>
        {
            args[0].clone()
        }
        _ => call("conj", vec![e.clone()]),
    }
}

pub fn modulus_expr(e: &Expr) -> Expr {
    if let Expr::Float(v) = e { return flo(v.abs()); }
    if let Some((a, b)) = gaussian(e) {
        let norm = simplify_add(vec![
            simplify_pow(rat(a.0, a.1), num(2)),
            simplify_pow(rat(b.0, b.1), num(2)),
        ]);
        return simplify_pow(norm, rat(1, 2));
    }
    if e.contains_symbol("%i") {
        if let Some((u, v)) = split_complex_parts(e) {
            let norm = simplify_add(vec![
                simplify_pow(u, num(2)),
                simplify_pow(v, num(2)),
            ]);
            return simplify(&simplify_pow(norm, rat(1, 2)));
        }
    }
    call("abs", vec![e.clone()])
}

pub fn argument_expr(e: &Expr) -> Expr {
    if let Expr::Float(v) = e {
        if *v > 0.0 { return num(0); }
        if *v < 0.0 { return sym("%pi"); }
        if *v == 0.0 { return sym("und"); }
        return call("arg", vec![e.clone()]);
    }
    if let Some((a, b)) = gaussian(e) {
        if a.0 == 0 && b.0 == 0 {
            return sym("und");
        }
        if b.0 == 0 {
            return if a.0 > 0 { num(0) } else { sym("%pi") };
        }
        if a.0 == 0 {
            let half = simplify_mul(vec![rat(1, 2), sym("%pi")]);
            return if b.0 > 0 { half } else { simplify_mul(vec![num(-1), half]) };
        }
        let abs_a = a.0.abs() * b.1;
        let abs_b = b.0.abs() * a.1;
        if abs_a == abs_b {
            let base = simplify_mul(vec![rat(1, 4), sym("%pi")]);
            let val = match (a.0 > 0, b.0 > 0) {
                (true, true) => base,
                (false, true) => simplify_mul(vec![num(3), base]),
                (false, false) => simplify_mul(vec![num(-3), base]),
                (true, false) => simplify_mul(vec![num(-1), base]),
            };
            return val;
        }
        return call("atan2", vec![rat(b.0, b.1), rat(a.0, a.1)]);
    }
    if e.contains_symbol("%i") {
        if let Some((u, v)) = split_complex_parts(e) {
            return simplify(&call("atan2", vec![v, u]));
        }
    }
    call("arg", vec![e.clone()])
}

pub fn roots_of_unity_point(z: (Q, Q), n: i128, k: i128) -> Option<Expr> {
    if n <= 0 || !(0..n).contains(&k) {
        return None;
    }
    let modulus = {
        let a = rat(z.0 .0, z.0 .1);
        let b = rat(z.1 .0, z.1 .1);
        simplify_pow(
            simplify_add(vec![simplify_pow(a, num(2)), simplify_pow(b, num(2))]),
            rat(1, 2),
        )
    };
    let r = simplify_pow(modulus, rat(1, n));
    let theta = argument_expr(&gaussian_expr(z));
    let angle = simplify_add(vec![
        theta,
        simplify_mul(vec![num(2 * k), sym("%pi")]),
    ]);
    let angle = simplify_mul(vec![rat(1, n), angle]);
    Some(simplify_mul(vec![
        r,
        simplify_add(vec![
            call("cos", vec![angle.clone()]),
            simplify_mul(vec![sym("%i"), call("sin", vec![angle])]),
        ]),
    ]))
}

pub fn elementary_complex_call(name: &str, arg: &Expr) -> Option<Expr> {
    let lname = name.to_ascii_lowercase();
    let (u, v) = split_complex_parts(arg)?;
    if v.is_zero() {
        return None;
    }
    let result = match lname.as_str() {
        "exp" => {
            let eu = call("exp", vec![u]);
            simplify_add(vec![
                simplify_mul(vec![eu.clone(), call("cos", vec![v.clone()])]),
                simplify_mul(vec![sym("%i"), eu, call("sin", vec![v])]),
            ])
        }
        _ => return None,
    };
    Some(result)
}

// ---------------------------------------------------------------------------
// Complex plots: domain coloring, fractals and conformal images

use crate::plot::{Curve2D, DensityGrid, Mesh3D};

fn hsv_color(h: f64, s: f64, v: f64) -> [u8; 4] {
    let h = h.rem_euclid(1.0) * 6.0;
    let c = v * s;
    let x = c * (1.0 - ((h % 2.0) - 1.0).abs());
    let m = v - c;
    let (r, g, b) = match h.floor() as i32 {
        0 => (c, x, 0.0),
        1 => (x, c, 0.0),
        2 => (0.0, c, x),
        3 => (0.0, x, c),
        4 => (x, 0.0, c),
        _ => (c, 0.0, x),
    };
    [
        ((r + m).clamp(0.0, 1.0) * 255.0).round() as u8,
        ((g + m).clamp(0.0, 1.0) * 255.0).round() as u8,
        ((b + m).clamp(0.0, 1.0) * 255.0).round() as u8,
        255,
    ]
}

pub fn domain_coloring_grid(
    f: &Expr,
    x_min: f64,
    x_max: f64,
    y_min: f64,
    y_max: f64,
    width: usize,
    height: usize,
) -> DensityGrid {
    let width = width.max(2);
    let height = height.max(2);
    let mut rgba = Vec::with_capacity(width * height * 4);
    for j in 0..height {
        let y = y_max - (y_max - y_min) * j as f64 / (height - 1) as f64;
        for i in 0..width {
            let x = x_min + (x_max - x_min) * i as f64 / (width - 1) as f64;
            let z = C64::new(x, y);
            let color = if let Some(w) =
                eval_complex(f, &[("z", z), ("x", C64::real(x)), ("y", C64::real(y))])
            {
                let mag = w.abs();
                let hue = (w.arg() + std::f64::consts::PI) / (2.0 * std::f64::consts::PI);
                let logmag = if mag > 1e-12 { mag.log10() } else { -12.0 };
                let bands = 0.5 + 0.5 * (logmag * 2.0 * std::f64::consts::PI).cos();
                let value = (0.48 + 0.36 * logmag.tanh()) * (0.82 + 0.18 * bands);
                hsv_color(hue, 0.82, value.clamp(0.06, 1.0))
            } else {
                [24, 25, 30, 255]
            };
            rgba.extend_from_slice(&color);
        }
    }
    DensityGrid {
        width,
        height,
        rgba,
    }
}

fn escape_color(iterations: f64, max_iter: u32) -> [u8; 4] {
    if iterations >= max_iter as f64 {
        return [12, 14, 24, 255];
    }
    let t = (iterations / max_iter as f64).clamp(0.0, 1.0);
    let hue = 0.72 - 0.58 * t;
    let value = 0.28 + 0.68 * (1.0 - t).powf(0.45);
    hsv_color(hue, 0.82, value)
}

pub fn mandelbrot_grid(
    x_min: f64,
    x_max: f64,
    y_min: f64,
    y_max: f64,
    width: usize,
    height: usize,
    max_iter: u32,
) -> DensityGrid {
    let width = width.max(2);
    let height = height.max(2);
    let max_iter = max_iter.clamp(10, 2000);
    let mut rgba = Vec::with_capacity(width * height * 4);
    for j in 0..height {
        let cy = y_max - (y_max - y_min) * j as f64 / (height - 1) as f64;
        for i in 0..width {
            let cx = x_min + (x_max - x_min) * i as f64 / (width - 1) as f64;
            let mut z = C64::zero();
            let mut iter = 0u32;
            let mut escaped = None;
            while iter < max_iter {
                z = z.mul(z).add(C64::new(cx, cy));
                if z.abs() > 4.0 {
                    let smooth = iter as f64 + 1.0 - (z.abs().max(1.0).ln().ln() / std::f64::consts::LN_2);
                    escaped = Some(smooth.max(0.0));
                    break;
                }
                iter += 1;
            }
            let color = match escaped {
                Some(v) => escape_color(v, max_iter),
                None => [12, 14, 24, 255],
            };
            rgba.extend_from_slice(&color);
        }
    }
    DensityGrid {
        width,
        height,
        rgba,
    }
}

pub fn julia_grid(
    c: C64,
    x_min: f64,
    x_max: f64,
    y_min: f64,
    y_max: f64,
    width: usize,
    height: usize,
    max_iter: u32,
) -> DensityGrid {
    let width = width.max(2);
    let height = height.max(2);
    let max_iter = max_iter.clamp(10, 2000);
    let mut rgba = Vec::with_capacity(width * height * 4);
    for j in 0..height {
        let y = y_max - (y_max - y_min) * j as f64 / (height - 1) as f64;
        for i in 0..width {
            let x = x_min + (x_max - x_min) * i as f64 / (width - 1) as f64;
            let mut z = C64::new(x, y);
            let mut iter = 0u32;
            let mut escaped = None;
            while iter < max_iter {
                z = z.mul(z).add(c);
                if z.abs() > 4.0 {
                    let smooth = iter as f64 + 1.0 - (z.abs().max(1.0).ln().ln() / std::f64::consts::LN_2);
                    escaped = Some(smooth.max(0.0));
                    break;
                }
                iter += 1;
            }
            let color = match escaped {
                Some(v) => escape_color(v, max_iter),
                None => [12, 14, 24, 255],
            };
            rgba.extend_from_slice(&color);
        }
    }
    DensityGrid {
        width,
        height,
        rgba,
    }
}

pub fn conformal_grid_curves(
    f: &Expr,
    x_min: f64,
    x_max: f64,
    y_min: f64,
    y_max: f64,
    grid_lines: usize,
) -> Vec<Curve2D> {
    let lines = grid_lines.clamp(3, 30);
    let samples = 120usize;
    let mut segments = Vec::new();
    for k in 0..lines {
        let t = k as f64 / (lines - 1) as f64;
        let x = x_min + (x_max - x_min) * t;
        let mut current = Vec::new();
        for s in 0..samples {
            let y = y_min + (y_max - y_min) * s as f64 / (samples - 1) as f64;
            match eval_complex(f, &[("z", C64::new(x, y))]) {
                Some(w) if w.is_finite() && w.abs() < 1e6 => current.push([w.re, w.im]),
                _ => {
                    if current.len() >= 2 {
                        segments.push(std::mem::take(&mut current));
                    } else {
                        current.clear();
                    }
                }
            }
        }
        if current.len() >= 2 {
            segments.push(current);
        }
    }
    for k in 0..lines {
        let t = k as f64 / (lines - 1) as f64;
        let y = y_min + (y_max - y_min) * t;
        let mut current = Vec::new();
        for s in 0..samples {
            let x = x_min + (x_max - x_min) * s as f64 / (samples - 1) as f64;
            match eval_complex(f, &[("z", C64::new(x, y))]) {
                Some(w) if w.is_finite() && w.abs() < 1e6 => current.push([w.re, w.im]),
                _ => {
                    if current.len() >= 2 {
                        segments.push(std::mem::take(&mut current));
                    } else {
                        current.clear();
                    }
                }
            }
        }
        if current.len() >= 2 {
            segments.push(current);
        }
    }
    vec![Curve2D {
        label: format!("w = {}", crate::format::plain(f)),
        segments,
    }]
}

pub fn complex_modulus_mesh(
    f: &Expr,
    x_min: f64,
    x_max: f64,
    y_min: f64,
    y_max: f64,
    grid: usize,
) -> Option<Mesh3D> {
    let n = grid.clamp(10, 80);
    let mut vertices = Vec::new();
    let mut index = vec![None; n * n];
    let mut max_z = 0.0f64;
    for j in 0..n {
        let y = y_min + (y_max - y_min) * j as f64 / (n - 1) as f64;
        for i in 0..n {
            let x = x_min + (x_max - x_min) * i as f64 / (n - 1) as f64;
            if let Some(w) = eval_complex(f, &[("z", C64::new(x, y))]) {
                let z = w.abs();
                if z.is_finite() && z < 1e6 {
                    max_z = max_z.max(z);
                    index[j * n + i] = Some(vertices.len() as u32);
                    vertices.push([x, y, z]);
                }
            }
        }
    }
    if vertices.is_empty() {
        return None;
    }
    let _ = max_z;
    let mut triangles = Vec::new();
    for j in 0..n - 1 {
        for i in 0..n - 1 {
            let a = index[j * n + i];
            let b = index[j * n + i + 1];
            let c = index[(j + 1) * n + i + 1];
            let d = index[(j + 1) * n + i];
            if let (Some(a), Some(b), Some(c), Some(d)) = (a, b, c, d) {
                triangles.push([a, b, c]);
                triangles.push([a, c, d]);
            }
        }
    }
    if triangles.is_empty() {
        None
    } else {
        Some(Mesh3D {
            label: format!("|{}|", crate::format::plain(f)),
            vertices,
            triangles,
        })
    }
}

// ---------------------------------------------------------------------------
// Complex contour paths and numerical contour integration

#[derive(Clone, Debug)]
pub enum ComplexPath {
    Circle {
        center: C64,
        radius: f64,
        t0: f64,
        t1: f64,
    },
    Segment {
        a: C64,
        b: C64,
    },
    Polygon {
        points: Vec<C64>,
    },
}

fn eval_path_point(path: &ComplexPath, t: f64) -> Option<(C64, C64)> {
    match path {
        ComplexPath::Circle {
            center,
            radius,
            t0,
            t1,
        } => {
            let theta = t0 + (t1 - t0) * t;
            let e = C64::new(theta.cos(), theta.sin());
            let z = center.add(e.scale(*radius));
            let dz = C64::new(-theta.sin(), theta.cos()).scale(*radius * (t1 - t0));
            Some((z, dz))
        }
        ComplexPath::Segment { a, b } => {
            let z = a.add(b.sub(*a).scale(t));
            Some((z, b.sub(*a)))
        }
        ComplexPath::Polygon { .. } => None,
    }
}

fn simpson_complex<F: Fn(f64) -> Option<C64>>(f: &F, a: f64, b: f64, n: usize) -> Option<C64> {
    if n < 2 || n % 2 != 0 {
        return None;
    }
    let h = (b - a) / n as f64;
    let mut sum = f(a)?;
    for k in 1..n {
        let t = a + h * k as f64;
        let value = f(t)?;
        sum = sum.add(value.scale(if k % 2 == 0 { 2.0 } else { 4.0 }));
    }
    sum = sum.add(f(b)?);
    let result = sum.scale(h / 3.0);
    result.is_finite().then_some(result)
}

pub fn integrate_complex_path<F: Fn(C64, C64) -> Option<C64>>(
    path: &ComplexPath,
    integrand: F,
) -> Result<C64, String> {
    integrate_complex_path_dyn(path, &integrand)
}

fn integrate_complex_path_dyn(
    path: &ComplexPath,
    integrand: &dyn Fn(C64, C64) -> Option<C64>,
) -> Result<C64, String> {
    match path {
        ComplexPath::Polygon { points } => {
            if points.len() < 2 {
                return Err("contour_integral: polygon needs at least two points".to_string());
            }
            let mut total = C64::zero();
            for pair in points.windows(2) {
                let segment = ComplexPath::Segment {
                    a: pair[0],
                    b: pair[1],
                };
                total = total.add(integrate_complex_path_dyn(&segment, integrand)?);
            }
            if points.first() != points.last() {
                let segment = ComplexPath::Segment {
                    a: *points.last().unwrap(),
                    b: points[0],
                };
                total = total.add(integrate_complex_path_dyn(&segment, integrand)?);
            }
            Ok(total)
        }
        _ => {
            let f = |t: f64| -> Option<C64> {
                let (z, dz) = eval_path_point(path, t)?;
                let value = integrand(z, dz)?;
                value.is_finite().then_some(value)
            };
            simpson_complex(&f, 0.0, 1.0, 2048)
                .ok_or_else(|| "contour_integral: integrand was not finite on the path".to_string())
        }
    }
}

pub fn contour_integral_numeric(
    f: &Expr,
    z_var: &str,
    path: &ComplexPath,
) -> Result<C64, String> {
    integrate_complex_path(path, |z, dz| {
        let value = eval_complex(f, &[(z_var, z)])?;
        Some(value.mul(dz))
    })
}

pub fn winding_number(path: &ComplexPath, point: C64) -> Result<f64, String> {
    let integral = integrate_complex_path(path, |z, dz| {
        let diff = z.sub(point);
        let quotient = dz.div(diff)?;
        Some(quotient.scale(1.0 / (2.0 * std::f64::consts::PI)))
    })?;
    let rounded = integral.im.round();
    if (integral.im - rounded).abs() < 1e-6 {
        Ok(rounded)
    } else {
        Ok(integral.im)
    }
}

pub fn parse_complex_path(expr: &Expr) -> Result<ComplexPath, String> {
    let Expr::Call(name, args) = expr else {
        return Err(
            "path must be circle(center, radius), segment(a, b) or polygon([points])"
                .to_string(),
        );
    };
    let lname = name.to_ascii_lowercase();
    let real_arg = |e: &Expr| -> Result<f64, String> {
        let v = eval_complex(e, &[]).ok_or_else(|| "path argument must be numeric".to_string())?;
        if v.im.abs() > 1e-12 {
            return Err("path argument must be real".to_string());
        }
        Ok(v.re)
    };
    let point_arg = |e: &Expr| -> Result<C64, String> {
        eval_complex(e, &[]).ok_or_else(|| "path endpoint must be a complex number".to_string())
    };
    match lname.as_str() {
        "circle" if args.len() == 2 || args.len() == 4 => {
            let center = point_arg(&args[0])?;
            let radius = real_arg(&args[1])?;
            if radius <= 0.0 || !radius.is_finite() {
                return Err("circle: radius must be a positive finite number".to_string());
            }
            let (t0, t1) = if args.len() == 4 {
                (real_arg(&args[2])?, real_arg(&args[3])?)
            } else {
                (0.0, 2.0 * std::f64::consts::PI)
            };
            Ok(ComplexPath::Circle {
                center,
                radius,
                t0,
                t1,
            })
        }
        "segment" | "line" if args.len() == 2 => Ok(ComplexPath::Segment {
            a: point_arg(&args[0])?,
            b: point_arg(&args[1])?,
        }),
        "polygon" if args.len() == 1 => {
            let Expr::List(items) = &args[0] else {
                return Err("polygon: expected a list of complex points".to_string());
            };
            let mut points = Vec::with_capacity(items.len());
            for item in items {
                points.push(point_arg(item)?);
            }
            Ok(ComplexPath::Polygon { points })
        }
        _ => Err(
            "path must be circle(center, radius), segment(a, b) or polygon([points])"
                .to_string(),
        ),
    }
}

// ---------------------------------------------------------------------------
// Laurent series, residues and singularity classification

use std::collections::BTreeMap;

type Series = BTreeMap<i32, Expr>;

fn series_clean(mut map: Series, lo: i32, hi: i32) -> Series {
    map.retain(|exp, coeff| *exp >= lo && *exp <= hi && !simplify(coeff).is_zero());
    map
}

fn series_term(exp: i32, coeff: Expr, lo: i32, hi: i32) -> Series {
    let mut map = Series::new();
    if exp >= lo && exp <= hi {
        let coeff = simplify(&coeff);
        if !coeff.is_zero() {
            map.insert(exp, coeff);
        }
    }
    map
}

fn series_add(a: &Series, b: &Series, lo: i32, hi: i32) -> Series {
    let mut out = a.clone();
    for (exp, coeff) in b {
        let combined = match out.get(exp) {
            Some(existing) => simplify_add(vec![existing.clone(), coeff.clone()]),
            None => coeff.clone(),
        };
        if combined.is_zero() {
            out.remove(exp);
        } else {
            out.insert(*exp, combined);
        }
    }
    series_clean(out, lo, hi)
}

fn series_neg(a: &Series) -> Series {
    a.iter()
        .map(|(exp, coeff)| (*exp, simplify_mul(vec![num(-1), coeff.clone()])))
        .filter(|(_, coeff)| !coeff.is_zero())
        .collect()
}

fn series_mul(a: &Series, b: &Series, lo: i32, hi: i32) -> Series {
    let mut out = Series::new();
    for (ea, ca) in a {
        for (eb, cb) in b {
            let exp = ea + eb;
            if exp < lo || exp > hi {
                continue;
            }
            let term = simplify_mul(vec![ca.clone(), cb.clone()]);
            if term.is_zero() {
                continue;
            }
            let combined = match out.get(&exp) {
                Some(existing) => simplify_add(vec![existing.clone(), term]),
                None => term,
            };
            if combined.is_zero() {
                out.remove(&exp);
            } else {
                out.insert(exp, combined);
            }
        }
    }
    series_clean(out, lo, hi)
}

fn series_leading(a: &Series) -> Option<(i32, Expr)> {
    a.iter().next().map(|(exp, coeff)| (*exp, coeff.clone()))
}

fn series_inv(a: &Series, lo: i32, hi: i32) -> Result<Series, String> {
    let (min_exp, lead) = series_leading(a)
        .ok_or_else(|| "laurent: cannot invert the zero series".to_string())?;
    let lead_inv = simplify_pow(lead.clone(), num(-1));
    let mut normalized = Series::new();
    for (exp, coeff) in a {
        let shifted = exp - min_exp;
        let value = simplify_mul(vec![coeff.clone(), lead_inv.clone()]);
        if !value.is_zero() {
            normalized.insert(shifted, value);
        }
    }
    normalized.remove(&0);
    let h = series_clean(normalized, 1, hi);
    let neg_h = series_neg(&h);
    let mut term = series_term(0, num(1), lo, hi);
    let mut sum = term.clone();
    for _ in 0..64 {
        term = series_mul(&term, &neg_h, lo, hi);
        if term.is_empty() {
            break;
        }
        sum = series_add(&sum, &term, lo, hi);
    }
    let mut result = Series::new();
    for (exp, coeff) in sum {
        let shifted = exp - min_exp;
        if shifted < lo || shifted > hi {
            continue;
        }
        let value = simplify_mul(vec![coeff, lead_inv.clone()]);
        if !value.is_zero() {
            result.insert(shifted, value);
        }
    }
    Ok(series_clean(result, lo, hi))
}

fn series_pow_int(base: &Series, exponent: i128, lo: i32, hi: i32) -> Result<Series, String> {
    if exponent.abs() > 64 {
        return Err("laurent: integer exponent is too large".to_string());
    }
    if exponent == 0 {
        return Ok(series_term(0, num(1), lo, hi));
    }
    let mut n = exponent.abs();
    let mut b = base.clone();
    let mut acc = series_term(0, num(1), lo, hi);
    while n > 0 {
        if n & 1 == 1 {
            acc = series_mul(&acc, &b, lo, hi);
        }
        n >>= 1;
        if n > 0 {
            b = series_mul(&b, &b, lo, hi);
        }
    }
    if exponent < 0 {
        series_inv(&acc, lo, hi)
    } else {
        Ok(acc)
    }
}

fn series_exp(arg: &Series, lo: i32, hi: i32) -> Result<Series, String> {
    let a0 = arg.get(&0).cloned().unwrap_or_else(|| num(0));
    let mut h = arg.clone();
    h.remove(&0);
    let factor = simplify_call("exp", vec![a0]);
    if h.is_empty() {
        return Ok(series_term(0, factor, lo, hi));
    }
    let mut result = series_term(0, num(1), lo, hi);
    let mut term = result.clone();
    for k in 1..=64i32 {
        term = series_mul(&term, &h, lo, hi);
        if term.is_empty() {
            break;
        }
        term = term
            .into_iter()
            .map(|(exp, coeff)| (exp, simplify_mul(vec![coeff, simplify_pow(num(k as i128), num(-1))])))
            .collect();
        result = series_add(&result, &term, lo, hi);
    }
    let mut out = Series::new();
    for (exp, coeff) in result {
        let value = simplify_mul(vec![factor.clone(), coeff]);
        if !value.is_zero() {
            out.insert(exp, value);
        }
    }
    Ok(series_clean(out, lo, hi))
}

fn series_sin_cos(
    arg: &Series,
    is_cos: bool,
    hyperbolic: bool,
    lo: i32,
    hi: i32,
) -> Result<Series, String> {
    let a0 = arg.get(&0).cloned().unwrap_or_else(|| num(0));
    let mut h = arg.clone();
    h.remove(&0);
    let base_fn = |name: &str, val: &Expr| -> Expr {
        let mapped = if hyperbolic {
            if name == "sin" { "sinh" } else { "cosh" }
        } else {
            name
        };
        simplify_call(mapped, vec![val.clone()])
    };
    let sin0 = base_fn("sin", &a0);
    let cos0 = base_fn("cos", &a0);
    let mut sin_h = series_term(0, num(0), lo, hi);
    let mut cos_h = series_term(0, num(1), lo, hi);
    let mut power = series_term(0, num(1), lo, hi);
    let mut factorial = 1i128;
    for k in 1..=64i32 {
        power = series_mul(&power, &h, lo, hi);
        if power.is_empty() {
            break;
        }
        factorial = factorial.saturating_mul(k as i128);
        let inv = simplify_pow(num(factorial), num(-1));
        let mut term = Series::new();
        for (exp, coeff) in &power {
            let value = simplify_mul(vec![coeff.clone(), inv.clone()]);
            if !value.is_zero() {
                term.insert(*exp, value);
            }
        }
        if k % 2 == 1 {
            let sign = if hyperbolic {
                1
            } else if ((k - 1) / 2) % 2 == 0 {
                1
            } else {
                -1
            };
            let term_signed = if sign < 0 { series_neg(&term) } else { term };
            sin_h = series_add(&sin_h, &term_signed, lo, hi);
        } else {
            let sign = if hyperbolic {
                1
            } else if (k / 2 - 1) % 2 == 0 {
                1
            } else {
                -1
            };
            let term_signed = if sign < 0 { series_neg(&term) } else { term };
            cos_h = series_add(&cos_h, &term_signed, lo, hi);
        }
    }
    let result = if is_cos {
        let a = series_mul(&series_term(0, cos0, lo, hi), &cos_h, lo, hi);
        let b = series_mul(&series_term(0, sin0, lo, hi), &sin_h, lo, hi);
        series_add(&a, &series_neg(&b), lo, hi)
    } else {
        let a = series_mul(&series_term(0, sin0, lo, hi), &cos_h, lo, hi);
        let b = series_mul(&series_term(0, cos0, lo, hi), &sin_h, lo, hi);
        series_add(&a, &b, lo, hi)
    };
    Ok(result)
}

fn series_log(arg: &Series, lo: i32, hi: i32) -> Result<Series, String> {
    let (min_exp, a0) = series_leading(arg)
        .ok_or_else(|| "laurent: log of zero series".to_string())?;
    if min_exp < 0 {
        return Err("laurent: log of a series with a pole is not supported".to_string());
    }
    let mut h = arg.clone();
    h.remove(&0);
    let a0_inv = simplify_pow(a0.clone(), num(-1));
    let h = h
        .into_iter()
        .map(|(exp, coeff)| (exp, simplify_mul(vec![coeff, a0_inv.clone()])))
        .collect::<Series>();
    let mut result = series_term(0, simplify_call("log", vec![a0]), lo, hi);
    let mut term = series_term(0, num(1), lo, hi);
    for k in 1..=64i32 {
        term = series_mul(&term, &h, lo, hi);
        if term.is_empty() {
            break;
        }
        let inv_k = simplify_pow(num(k as i128), num(-1));
        let factor = if k % 2 == 1 { inv_k } else { simplify_mul(vec![num(-1), inv_k]) };
        let signed = term
            .iter()
            .map(|(exp, coeff)| (*exp, simplify_mul(vec![coeff.clone(), factor.clone()])))
            .collect::<Series>();
        result = series_add(&result, &signed, lo, hi);
    }
    Ok(series_clean(result, lo, hi))
}

fn series_from_expr(
    e: &Expr,
    var: &str,
    point: &Expr,
    lo: i32,
    hi: i32,
    depth: u32,
) -> Result<Series, String> {
    if depth > 32 {
        return Err("laurent: expression is too deeply nested".to_string());
    }
    if !e.contains_var(var) {
        return Ok(series_term(0, simplify(e), lo, hi));
    }
    match e {
        Expr::Sym(s) if s == var => {
            let zero = series_term(0, point.clone(), lo, hi);
            let linear = series_term(1, num(1), lo, hi);
            Ok(series_add(&zero, &linear, lo, hi))
        }
        Expr::Add(items) => {
            let mut acc = Series::new();
            for item in items {
                let part = series_from_expr(item, var, point, lo, hi, depth + 1)?;
                acc = series_add(&acc, &part, lo, hi);
            }
            Ok(acc)
        }
        Expr::Mul(items) => {
            let mut acc = series_term(0, num(1), lo, hi);
            for item in items {
                let part = series_from_expr(item, var, point, lo, hi, depth + 1)?;
                acc = series_mul(&acc, &part, lo, hi);
            }
            Ok(acc)
        }
        Expr::Pow(base, exp) => {
            if exp.contains_var(var) {
                return Err("laurent: variable exponent is not supported".to_string());
            }
            let n = exp
                .as_int()
                .ok_or_else(|| "laurent: only integer powers are supported".to_string())?;
            let base_series = series_from_expr(base, var, point, lo, hi, depth + 1)?;
            series_pow_int(&base_series, n, lo, hi)
        }
        Expr::Call(name, args) if args.len() == 1 => {
            let lname = name.to_ascii_lowercase();
            let arg = series_from_expr(&args[0], var, point, lo, hi, depth + 1)?;
            match lname.as_str() {
                "exp" => series_exp(&arg, lo, hi),
                "sin" => series_sin_cos(&arg, false, false, lo, hi),
                "cos" => series_sin_cos(&arg, true, false, lo, hi),
                "sinh" => series_sin_cos(&arg, false, true, lo, hi),
                "cosh" => series_sin_cos(&arg, true, true, lo, hi),
                "tan" => {
                    let s = series_sin_cos(&arg, false, false, lo, hi)?;
                    let c = series_sin_cos(&arg, true, false, lo, hi)?;
                    series_mul(&s, &series_inv(&c, lo, hi)?, lo, hi).pipe_ok()
                }
                "tanh" => {
                    let s = series_sin_cos(&arg, false, true, lo, hi)?;
                    let c = series_sin_cos(&arg, true, true, lo, hi)?;
                    series_mul(&s, &series_inv(&c, lo, hi)?, lo, hi).pipe_ok()
                }
                "log" | "ln" => series_log(&arg, lo, hi),
                _ => {
                    if arg.len() == 1 && arg.contains_key(&0) {
                        Ok(series_term(0, simplify_call(name, vec![arg[&0].clone()]), lo, hi))
                    } else {
                        Err(format!("laurent: unsupported function {} in series", name))
                    }
                }
            }
        }
        _ => Err("laurent: unsupported expression in series expansion".to_string()),
    }
}

trait PipeOk: Sized {
    fn pipe_ok(self) -> Result<Self, String> {
        Ok(self)
    }
}
impl PipeOk for Series {}

pub fn laurent_series(
    expr: &Expr,
    var: &str,
    point: &Expr,
    order: i128,
) -> Result<Expr, String> {
    let order = order.max(0).min(32) as i32;
    let lo = -32;
    let hi = order.max(2) + 32;
    let mut series = series_from_expr(expr, var, point, lo, hi, 0)?;
    series.retain(|exp, _| *exp >= -order.max(8) && *exp <= order.max(2));
    let delta = simplify_add(vec![sym(var), simplify_mul(vec![num(-1), point.clone()])]);
    let mut terms = Vec::new();
    for (exp, coeff) in series.into_iter().rev() {
        if coeff.is_zero() {
            continue;
        }
        let term = if exp == 0 {
            coeff
        } else {
            simplify_mul(vec![coeff, simplify_pow(delta.clone(), num(exp as i128))])
        };
        terms.push(term);
    }
    if terms.is_empty() {
        Ok(num(0))
    } else {
        Ok(simplify_add(terms))
    }
}

pub fn residue(expr: &Expr, var: &str, point: &Expr) -> Result<Expr, String> {
    let lo = -32;
    let hi = 40;
    let series = series_from_expr(expr, var, point, lo, hi, 0)?;
    Ok(series.get(&-1).cloned().unwrap_or_else(|| num(0)))
}

/// Returns `(kind, pole_order)` where kind is `removable`, `pole` or `essential`.
pub fn classify_singularity(
    expr: &Expr,
    var: &str,
    point: &Expr,
) -> Result<(&'static str, i128), String> {
    let lo = -32;
    let hi = 40;
    let series = match series_from_expr(expr, var, point, lo, hi, 0) {
        Ok(s) => s,
        Err(_) => return Ok(("essential", 0)),
    };
    let min_exp = series.keys().next().copied().unwrap_or(0);
    if min_exp >= 0 {
        return Ok(("removable", 0));
    }
    // If the principal part reaches the truncation floor of an essential
    // singularity (or an exponential/trig composition with poles), label it essential.
    let has_essential_shape = match expr {
        Expr::Call(name, args) if args.len() == 1 && args[0].contains_var(var) => {
            matches!(
                name.to_ascii_lowercase().as_str(),
                "exp" | "sin" | "cos" | "sinh" | "cosh" | "tan"
            ) && series_from_expr(&args[0], var, point, -4, 4, 0)
                .map(|s| s.keys().next().copied().unwrap_or(0) < 0)
                .unwrap_or(false)
        }
        _ => false,
    };
    if has_essential_shape {
        return Ok(("essential", 0));
    }
    Ok(("pole", (-min_exp) as i128))
}

/// Durand-Kerner complex polynomial root finder (Fundamental Theorem of Algebra).
pub fn all_roots(poly: &Expr, var: &str) -> Result<Vec<C64>, String> {
    let coeffs_expr = crate::calculus::poly_coeffs(poly, var)
        .ok_or_else(|| format!("allroots: expression is not a polynomial in {}", var))?;
    if coeffs_expr.len() <= 1 {
        return Ok(Vec::new());
    }
    let mut coeffs = Vec::with_capacity(coeffs_expr.len());
    for c in &coeffs_expr {
        let value = eval_complex(c, &[]).ok_or_else(|| {
            "allroots: polynomial coefficients must be numeric".to_string()
        })?;
        coeffs.push(value);
    }
    let degree = coeffs.len() - 1;
    if coeffs[degree].abs() == 0.0 {
        return Err("allroots: leading coefficient is zero".to_string());
    }
    let lead = coeffs[degree];
    let coeffs: Vec<C64> = coeffs
        .into_iter()
        .map(|c| c.div(lead).unwrap_or(C64::zero()))
        .collect();
    let radius = 1.0
        + coeffs[..degree]
            .iter()
            .map(|c| c.abs())
            .fold(0.0f64, f64::max);
    let mut roots: Vec<C64> = (0..degree)
        .map(|k| {
            let angle = 2.0 * std::f64::consts::PI * k as f64 / degree as f64 + 0.4;
            C64::new(radius * angle.cos(), radius * angle.sin())
        })
        .collect();
    let eval = |z: C64| -> C64 {
        let mut acc = C64::zero();
        for c in coeffs.iter().rev() {
            acc = acc.mul(z).add(*c);
        }
        acc
    };
    for _ in 0..500 {
        let mut max_delta = 0.0f64;
        for i in 0..degree {
            let zi = roots[i];
            let p = eval(zi);
            let mut denom = C64::one();
            for (j, zj) in roots.iter().enumerate() {
                if i != j {
                    denom = denom.mul(zi.sub(*zj));
                }
            }
            let Some(step) = p.div(denom) else {
                continue;
            };
            let next = zi.sub(step);
            max_delta = max_delta.max(step.abs());
            roots[i] = next;
        }
        if max_delta < 1e-13 {
            break;
        }
    }
    roots.sort_by(|a, b| {
        a.re.partial_cmp(&b.re)
            .unwrap_or(std::cmp::Ordering::Equal)
            .then_with(|| a.im.partial_cmp(&b.im).unwrap_or(std::cmp::Ordering::Equal))
    });
    Ok(roots)
}
