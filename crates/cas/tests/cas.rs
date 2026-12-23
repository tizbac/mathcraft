use mathcraft_cas::calculus::differentiate;
use mathcraft_cas::parser::parse_expr;
use mathcraft_cas::simplify::numeric_eval_with;
use mathcraft_cas::Engine;

fn eval(engine: &mut Engine, input: &str) -> String {
    let r = engine.evaluate(input);
    if let Some(err) = r.error {
        panic!("{input}: {err}");
    }
    r.outputs.last().map(|o| o.text.clone()).unwrap_or_default()
}

fn latex(engine: &mut Engine, input: &str) -> String {
    let r = engine.evaluate(input);
    if let Some(err) = r.error {
        panic!("{input}: {err}");
    }
    r.outputs
        .last()
        .map(|o| o.latex.clone())
        .unwrap_or_default()
}

#[test]
fn arithmetic_and_simplification() {
    let mut e = Engine::new();
    assert_eq!(eval(&mut e, "2+3*4;"), "14");
    assert_eq!(eval(&mut e, "1/3+1/6;"), "1/2");
    assert_eq!(eval(&mut e, "2*x+3*x;"), "5*x");
    assert_eq!(eval(&mut e, "(x+1)^2;"), "(x + 1)^2");
    assert_eq!(eval(&mut e, "expand((x+1)^2);"), "x^2 + 2*x + 1");
    assert_eq!(eval(&mut e, "x^2/x;"), "x");
    assert_eq!(eval(&mut e, "2^10;"), "1024");
    assert_eq!(eval(&mut e, "sqrt(16);"), "4");
    assert_eq!(eval(&mut e, "sqrt(8);"), "2*sqrt(2)");
    assert_eq!(eval(&mut e, "a: 5; a^2;"), "25");
    assert_eq!(eval(&mut e, "a + %;"), "30");
    assert_eq!(eval(&mut e, "kill(all); 2+2;"), "4");
}

#[test]
fn calculus() {
    let mut e = Engine::new();
    assert_eq!(eval(&mut e, "diff(x^3, x);"), "3*x^2");
    assert_eq!(eval(&mut e, "diff(sin(x), x);"), "cos(x)");
    assert_eq!(eval(&mut e, "diff(sin(x)*x, x);"), "x*cos(x) + sin(x)");
    assert_eq!(eval(&mut e, "diff(exp(x^2), x);"), "2*x*exp(x^2)");
    assert_eq!(eval(&mut e, "integrate(x^2, x);"), "x^3/3");
    assert_eq!(eval(&mut e, "integrate(2*x+3, x);"), "x^2 + 3*x");
    assert_eq!(eval(&mut e, "integrate(sin(2*x), x);"), "-cos(2*x)/2");
    assert_eq!(eval(&mut e, "integrate(1/x, x);"), "log(x)");
    assert_eq!(eval(&mut e, "integrate(sin(x), x, 0, %pi);"), "2");
    let integral = eval(&mut e, "integrate(1/((7+cosh(x))^(1/4)), x);");
    assert!(integral.contains("appell_f1"), "{integral}");
    let integral_expr = parse_expr(&integral).expect("parse antiderivative");
    let derivative = differentiate(&integral_expr, "x").expect("differentiate antiderivative");
    for x in [-1.7, 0.3, 2.4] {
        let got = numeric_eval_with(&derivative, &[("x", x)]).expect("numeric derivative");
        let expected = 1.0 / (7.0 + f64::cosh(x)).powf(0.25);
        assert!(
            (got - expected).abs() < 1e-6,
            "x={x}: derivative={got}, expected={expected}"
        );
    }
    assert_eq!(eval(&mut e, "integrate(cos(e^x), x);"), "Ci(e^x)");
    assert_eq!(eval(&mut e, "integrate(sin(e^x), x);"), "Si(e^x)");
    let expected_fns: [(&str, fn(f64) -> f64); 2] =
        [("cos(e^x)", f64::cos), ("sin(e^x)", f64::sin)];
    for (input, expected) in expected_fns {
        let integral = eval(&mut e, &format!("integrate({input}, x);"));
        let expr = parse_expr(&integral).expect("parse special integral");
        let derivative = differentiate(&expr, "x").expect("differentiate special integral");
        let x = 0.7;
        let got = numeric_eval_with(&derivative, &[("x", x)]).expect("numeric derivative");
        let wanted = expected(x.exp());
        assert!((got - wanted).abs() < 1e-6, "{input}: {got} vs {wanted}");
    }
    assert_eq!(eval(&mut e, "cos(%pi);"), "-1");
    assert_eq!(eval(&mut e, "sin(%pi/2);"), "1");
}

#[test]
fn solving_and_matrices() {
    let mut e = Engine::new();
    let r = eval(&mut e, "solve(x^2-4=0, x);");
    assert!(r.contains("x = -2") && r.contains("x = 2"), "{r}");
    assert_eq!(eval(&mut e, "solve(2*x+3=7, x);"), "[x = 2]");
    assert_eq!(eval(&mut e, "determinant(matrix([1,2],[3,4]));"), "-2");
    assert_eq!(
        eval(&mut e, "inverse(matrix([1,2],[3,4]));"),
        "matrix([-2, 1], [3/2, -1/2])"
    );
    assert_eq!(eval(&mut e, "factor(x^2-1);"), "(x + 1)*(x - 1)");
}

#[test]
fn latex_output() {
    let mut e = Engine::new();
    assert_eq!(latex(&mut e, "1/(x+1);"), "\\frac{1}{\\left(x + 1\\right)}");
    assert_eq!(latex(&mut e, "sqrt(x);"), "\\sqrt{x}");
    assert_eq!(latex(&mut e, "sin(x)^2;"), "\\sin\\left(x\\right)^{2}");
    assert_eq!(
        latex(&mut e, "matrix([1,2],[3,4]);"),
        "\\begin{pmatrix}1 & 2 \\\\ 3 & 4\\end{pmatrix}"
    );
}
