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
