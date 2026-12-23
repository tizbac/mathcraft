//! Expression representation and exact rational helpers.

use std::fmt;

#[derive(Clone, Debug, PartialEq)]
pub enum Expr {
    /// Exact rational number, always normalized with a positive denominator.
    Num(i128, i128),
    /// Inexact floating point number.
    Float(f64),
    /// Symbol or constant (`x`, `%pi`, `%e`, `%i`, `done`, ...).
    Sym(String),
    Add(Vec<Expr>),
    Mul(Vec<Expr>),
    Pow(Box<Expr>, Box<Expr>),
    Dot(Box<Expr>, Box<Expr>),
    Call(String, Vec<Expr>),
    List(Vec<Expr>),
    Matrix(Vec<Vec<Expr>>),
    Eq(Box<Expr>, Box<Expr>),
    Assign(String, Box<Expr>),
    FuncDef(String, Vec<String>, Box<Expr>),
}

pub fn gcd(mut a: i128, mut b: i128) -> i128 {
    a = a.abs();
    b = b.abs();
    while b != 0 {
        let r = a % b;
        a = b;
        b = r;
    }
    if a == 0 { 1 } else { a }
}

pub fn norm_rat(n: i128, d: i128) -> (i128, i128) {
    if d == 0 {
        return (n, 0);
    }
    let (mut n, mut d) = (n, d);
    if d < 0 {
        n = -n;
        d = -d;
    }
    let g = gcd(n, d);
    (n / g, d / g)
}

pub fn num(n: i128) -> Expr {
    Expr::Num(n, 1)
}

pub fn rat(n: i128, d: i128) -> Expr {
    if d == 0 {
        return Expr::Float(f64::NAN);
    }
    let (n, d) = norm_rat(n, d);
    Expr::Num(n, d)
}

pub fn flo(v: f64) -> Expr {
    Expr::Float(v)
}

pub fn sym(s: &str) -> Expr {
    Expr::Sym(s.to_string())
}

pub fn add(items: Vec<Expr>) -> Expr {
    Expr::Add(items)
}

pub fn mul(items: Vec<Expr>) -> Expr {
    Expr::Mul(items)
}

pub fn pow(base: Expr, exp: Expr) -> Expr {
    Expr::Pow(Box::new(base), Box::new(exp))
}

pub fn call(name: &str, args: Vec<Expr>) -> Expr {
    Expr::Call(name.to_string(), args)
}

pub fn list(items: Vec<Expr>) -> Expr {
    Expr::List(items)
}

pub fn eq(lhs: Expr, rhs: Expr) -> Expr {
    Expr::Eq(Box::new(lhs), Box::new(rhs))
}

impl Expr {
    pub fn is_zero(&self) -> bool {
        match self {
            Expr::Num(n, _) => *n == 0,
            Expr::Float(v) => *v == 0.0,
            _ => false,
        }
    }

    pub fn is_one(&self) -> bool {
        match self {
            Expr::Num(n, d) => *n == 1 && *d == 1,
            Expr::Float(v) => *v == 1.0,
            _ => false,
        }
    }

    pub fn is_number(&self) -> bool {
        matches!(self, Expr::Num(_, _) | Expr::Float(_))
    }

    pub fn as_rational(&self) -> Option<(i128, i128)> {
        match self {
            Expr::Num(n, d) => Some((*n, *d)),
            Expr::Float(v) if v.is_finite() && v.fract() == 0.0 && v.abs() < 1e18 => {
                Some((*v as i128, 1))
            }
            _ => None,
        }
    }

    pub fn as_int(&self) -> Option<i128> {
        match self {
            Expr::Num(n, d) if *d == 1 => Some(*n),
            Expr::Float(v) if v.is_finite() && v.fract() == 0.0 && v.abs() < 1e18 => {
                Some(*v as i128)
            }
            _ => None,
        }
    }

    pub fn as_float(&self) -> Option<f64> {
        match self {
            Expr::Num(n, d) => {
                if *d == 0 {
                    None
                } else {
                    Some(*n as f64 / *d as f64)
                }
            }
            Expr::Float(v) => Some(*v),
            _ => None,
        }
    }

    pub fn is_negative_number(&self) -> bool {
        match self {
            Expr::Num(n, _) => *n < 0,
            Expr::Float(v) => *v < 0.0,
            _ => false,
        }
    }

    pub fn contains_var(&self, var: &str) -> bool {
        match self {
            Expr::Num(_, _) | Expr::Float(_) => false,
            Expr::Sym(s) => s == var,
            Expr::Add(items) | Expr::Mul(items) | Expr::List(items) => {
                items.iter().any(|e| e.contains_var(var))
            }
            Expr::Pow(a, b) | Expr::Eq(a, b) | Expr::Dot(a, b) => {
                a.contains_var(var) || b.contains_var(var)
            }
            Expr::Call(_, args) => args.iter().any(|e| e.contains_var(var)),
            Expr::Matrix(rows) => rows.iter().any(|r| r.iter().any(|e| e.contains_var(var))),
            Expr::Assign(_, e) | Expr::FuncDef(_, _, e) => e.contains_var(var),
        }
    }

    pub fn contains_float(&self) -> bool {
        match self {
            Expr::Float(_) => true,
            Expr::Num(_, _) | Expr::Sym(_) => false,
            Expr::Add(items) | Expr::Mul(items) | Expr::List(items) => {
                items.iter().any(|e| e.contains_float())
            }
            Expr::Pow(a, b) | Expr::Eq(a, b) | Expr::Dot(a, b) => {
                a.contains_float() || b.contains_float()
            }
            Expr::Call(_, args) => args.iter().any(|e| e.contains_float()),
            Expr::Matrix(rows) => rows.iter().any(|r| r.iter().any(|e| e.contains_float())),
            Expr::Assign(_, e) | Expr::FuncDef(_, _, e) => e.contains_float(),
        }
    }

    pub fn contains_symbol(&self, name: &str) -> bool {
        match self {
            Expr::Sym(s) => s == name,
            Expr::Add(items) | Expr::Mul(items) | Expr::List(items) => {
                items.iter().any(|e| e.contains_symbol(name))
            }
            Expr::Pow(a, b) | Expr::Eq(a, b) | Expr::Dot(a, b) => {
                a.contains_symbol(name) || b.contains_symbol(name)
            }
            Expr::Call(_, args) => args.iter().any(|e| e.contains_symbol(name)),
            Expr::Matrix(rows) => rows
                .iter()
                .any(|r| r.iter().any(|e| e.contains_symbol(name))),
            Expr::Assign(_, e) | Expr::FuncDef(_, _, e) => e.contains_symbol(name),
            Expr::Num(_, _) | Expr::Float(_) => false,
        }
    }
}

/// Split an expression into a leading minus sign and its positive counterpart.
/// Used by both the plain and TeX writers.
pub fn split_sign(e: &Expr) -> (bool, Expr) {
    match e {
        Expr::Num(n, d) if *n < 0 => (true, Expr::Num(-*n, *d)),
        Expr::Float(v) if *v < 0.0 => (true, Expr::Float(-*v)),
        Expr::Mul(items) => {
            let mut new_items = items.clone();
            let mut neg = false;
            if let Some(first) = new_items.first_mut() {
                match first {
                    Expr::Num(n, d) if *n < 0 => {
                        neg = true;
                        *n = -*n;
                    }
                    Expr::Float(v) if *v < 0.0 => {
                        neg = true;
                        *v = -*v;
                    }
                    _ => {}
                }
                if neg && new_items[0].is_one() && new_items.len() > 1 {
                    new_items.remove(0);
                }
            }
            let positive = if new_items.len() == 1 {
                new_items.remove(0)
            } else {
                Expr::Mul(new_items)
            };
            (neg, positive)
        }
        _ => (false, e.clone()),
    }
}

impl fmt::Display for Expr {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", crate::format::plain(self))
    }
}
