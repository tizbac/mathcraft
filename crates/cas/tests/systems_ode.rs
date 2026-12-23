use mathcraft_cas::Engine;

fn eval(input: &str) -> String {
    let mut engine = Engine::new();
    let response = engine.evaluate(input);
    if let Some(error) = response.error {
        panic!("{input}: {error}");
    }
    response
        .outputs
        .last()
        .map(|output| output.text.clone())
        .unwrap_or_default()
}

#[test]
fn solves_linear_and_nonlinear_systems() {
    assert_eq!(eval("solve([x+y=3,x-y=1],[x,y]);"), "[[x = 2, y = 1]]");
    assert_eq!(
        eval("solve([x+y=3,x*y=2],[x,y]);"),
        "[[x = 2, y = 1], [x = 1, y = 2]]"
    );
    assert_eq!(
        eval("solve([x+y+z=6,x-y=2,y+z=5],[x,y,z]);"),
        "[[x = 1, y = -1, z = 6]]"
    );
}

#[test]
fn solves_nonlinear_two_variable_systems() {
    assert_eq!(
        eval("solve([x^2+y^2=25,x*y=12],[x,y]);"),
        "[[x = -3, y = -4], [x = -4, y = -3], [x = 3, y = 4], [x = 4, y = 3]]"
    );
    assert_eq!(
        eval("solve([x^2+y^2=10,x^2-y^2=2],[x,y]);"),
        "[[x = -sqrt(6), y = -2], [x = -sqrt(6), y = 2], [x = sqrt(6), y = -2], [x = sqrt(6), y = 2]]"
    );
    assert_eq!(
        eval("solve([x^2+y^2=4,y=x^2-2],[x,y]);"),
        "[[x = 0, y = -2], [x = -sqrt(3), y = 1], [x = sqrt(3), y = 1]]"
    );
    assert_eq!(
        eval("solve(x^2+y^2=4,y);"),
        "[y = -sqrt(-x^2 + 4), y = sqrt(-x^2 + 4)]"
    );
    assert_eq!(
        eval("solve(x^2+y^2=0.5,[x,y]);"),
        "[y = -sqrt(-x^2 + 0.5), y = sqrt(-x^2 + 0.5)]"
    );
}

#[test]
fn solves_first_order_odes() {
    assert_eq!(eval("ode2('diff(y,x)=x*y,y,x);"), "y = %c*exp(x^2/2)");
    assert_eq!(
        eval("ode2('diff(y,x)+2*y=exp(x),y,x);"),
        "y = exp(-2*x)*(%c + exp(3*x)/3)"
    );
    assert_eq!(eval("ode2('diff(y,x)=x^2,y,x);"), "y = x^3/3 + %c");
    assert_eq!(eval("ode2('diff(y,x)=y^2,y,x);"), "-1/y = %c + x");
}

#[test]
fn solves_second_order_odes() {
    assert_eq!(
        eval("ode2('diff(y,x,2)-3*'diff(y,x)+2*y=0,y,x);"),
        "y = %k1*exp(2*x) + %k2*exp(x)"
    );
    assert_eq!(
        eval("ode2('diff(y,x,2)+y=0,y,x);"),
        "y = %k1*sin(x) + %k2*cos(x)"
    );
    assert_eq!(
        eval("ode2('diff(y,x,2)=2*x,y,x);"),
        "y = x^3/3 + %k2*x + %k1"
    );
}

#[test]
fn numeric_roots_and_linear_algebra() {
    let root = eval("find_root(x^2-2,x,1,2);");
    let root: f64 = root.trim().parse().expect("numeric root");
    assert!((root - 2.0_f64.sqrt()).abs() < 1e-10);
    assert!(eval("nsolve(x^2-2,x,1);").contains("1.41421356237"));
    assert_eq!(eval("rank(matrix([1,2,3],[2,4,6],[0,1,1]));"), "2");
    assert_eq!(eval("trace(matrix([1,2],[3,4]));"), "5");
    assert_eq!(eval("ident(2);"), "matrix([1, 0], [0, 1])");
    assert_eq!(eval("eigenvalues(matrix([1,2],[3,4]));").starts_with("[("), true);
}

#[test]
fn laplace_and_inverse_laplace() {
    assert_eq!(eval("laplace(t^2,t,s);"), "2/s^3");
    assert_eq!(eval("laplace(sin(2*t),t,s);"), "2/(s^2 + 4)");
    assert_eq!(eval("laplace(exp(-t),t,s);"), "(s + 1)^-1");
    assert_eq!(eval("ilaplace(1/s^3,s,t);"), "t^2/2");
    assert_eq!(eval("ilaplace(1/(s+1),s,t);"), "exp(-t)");
    assert_eq!(eval("ilaplace(1/(s^2+4),s,t);"), "sin(2*t)/2");
    assert_eq!(eval("ilaplace(s/(s^2+4),s,t);"), "cos(2*t)");
    assert_eq!(eval("ilaplace(1/(s^2-4),s,t);"), "sinh(2*t)/2");
    assert_eq!(eval("ilaplace(s/(s^2-4),s,t);"), "cosh(2*t)");
}

#[test]
fn mixed_partial_derivatives() {
    assert_eq!(eval("diff(x^2*y^3, x, y);"), "6*x*y^2");
    assert_eq!(eval("diff(x^2*y^3, x, 1, y, 2);"), "12*x*y");
}
