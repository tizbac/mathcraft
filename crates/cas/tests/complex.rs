use mathcraft_cas::complex::{eval_complex, C64};
use mathcraft_cas::parser::parse_expr;
use mathcraft_cas::plot::PlotSpec;
use mathcraft_cas::Engine;

fn eval(engine: &mut Engine, input: &str) -> String {
    let r = engine.evaluate(input);
    if let Some(error) = r.error {
        panic!("{input}: {error}");
    }
    r.outputs.last().map(|o| o.text.clone()).unwrap_or_default()
}

fn complex_value(text: &str) -> C64 {
    let expr = parse_expr(text).unwrap_or_else(|e| panic!("cannot parse {text}: {e}"));
    eval_complex(&expr, &[]).unwrap_or_else(|| panic!("cannot evaluate {text} as complex"))
}

fn assert_complex(text: &str, re: f64, im: f64, tol: f64) {
    let value = complex_value(text);
    assert!(
        (value.re - re).abs() < tol && (value.im - im).abs() < tol,
        "{text}: got {value:?}, expected ({re}, {im})"
    );
}

#[test]
fn complex_arithmetic_and_elementary_functions() {
    let mut e = Engine::new();
    assert_eq!(eval(&mut e, "%i^2;"), "-1");
    assert_eq!(eval(&mut e, "(1+%i)*(1-%i);"), "2");
    assert_eq!(eval(&mut e, "1/(1+%i);"), "1/2 - %i/2");
    assert_eq!(eval(&mut e, "sqrt(-4);"), "2*%i");
    assert_eq!(eval(&mut e, "exp(%i*%pi);"), "-1");
    assert_eq!(eval(&mut e, "sin(%i*x);"), "%i*sinh(x)");
    assert_eq!(eval(&mut e, "log(-1);"), "%i*%pi");
    assert_eq!(eval(&mut e, "log(%i);"), "%i*%pi/2");
    assert_eq!(eval(&mut e, "abs(3+4*%i);"), "5");
    assert_eq!(eval(&mut e, "re(3+4*%i);"), "3");
    assert_eq!(eval(&mut e, "im(3+4*%i);"), "4");
    assert_eq!(eval(&mut e, "conjugate(3+4*%i);"), "3 - 4*%i");
    assert_eq!(eval(&mut e, "arg(-1);"), "%pi");
    assert_eq!(eval(&mut e, "arg(1+%i);"), "%pi/4");
    assert_eq!(eval(&mut e, "polar(1+%i);"), "[sqrt(2), %pi/4]");
    assert_eq!(eval(&mut e, "roots(1, 4);"), "[1, %i, -1, -%i]");
    assert_eq!(eval(&mut e, "cis(%pi/2);"), "%i");
    assert_eq!(eval(&mut e, "complex(2, 3);"), "3*%i + 2");
    assert_eq!(eval(&mut e, "float(1+2*%i);"), "1 + 2*%i");
    assert_eq!(eval(&mut e, "allroots(x^3-1);").matches("x =").count(), 3);
    let roots = eval(&mut e, "allroots(z^4+1, z);");
    assert_eq!(roots.matches("z =").count(), 4);
    for part in roots.trim_matches(['[', ']']).split(", ") {
        let rhs = part.split_once('=').unwrap().1;
        let value = complex_value(rhs);
        let fourth = value.mul(value).mul(value).mul(value);
        assert!((fourth.re + 1.0).abs() < 1e-8 && fourth.im.abs() < 1e-8);
        let _ = C64::zero();
    }
}

#[test]
fn cauchy_riemann_and_complex_differentiation() {
    let mut e = Engine::new();
    assert_eq!(eval(&mut e, "complex_parts(z^2, z);"), "[-y^2 + x^2, 2*x*y]");
    assert_eq!(eval(&mut e, "cauchy_riemann(z^2, z);"), "[0, 0]");
    assert_eq!(eval(&mut e, "analytic(z^2, z);"), "true");
    assert_eq!(eval(&mut e, "cauchy_riemann(conjugate(z), z);"), "[2, 0]");
    assert_eq!(eval(&mut e, "analytic(conjugate(z), z);"), "false");
    assert_eq!(eval(&mut e, "cauchy_riemann(log(z), z);"), "[0, 0]");
    assert_eq!(eval(&mut e, "complex_diff(exp(z), z);"), "exp(z)");
}

#[test]
fn contour_integrals_residues_and_laurent_series() {
    let mut e = Engine::new();
    let around = eval(&mut e, "contour_integral(1/z, z, circle(0, 1));");
    assert_complex(&around, 0.0, 2.0 * std::f64::consts::PI, 1e-9);
    let zero = eval(&mut e, "contour_integral(z^2, z, circle(0, 1));");
    assert_complex(&zero, 0.0, 0.0, 1e-9);
    let pole = eval(&mut e, "contour_integral(1/(z-%i), z, circle(0, 2));");
    assert_complex(&pole, 0.0, 2.0 * std::f64::consts::PI, 1e-9);
    assert_eq!(eval(&mut e, "winding_number(circle(0, 2), 1+%i);"), "1");
    assert_eq!(eval(&mut e, "winding_number(circle(0, 1), 3);"), "0");

    assert_eq!(eval(&mut e, "residue(1/(z^2+1), z, %i);"), "-%i/2");
    assert_eq!(eval(&mut e, "residue(exp(z)/z^3, z, 0);"), "1/2");
    assert_eq!(eval(&mut e, "residue(1/z, z, 0);"), "1");
    let laurent = eval(&mut e, "laurent(exp(z)/z^3, z, 0, 3);");
    assert!(laurent.contains("1/(2*z)") && laurent.contains("z^3/720"), "{laurent}");
    assert_eq!(eval(&mut e, "singularity(1/(z-%i)^2, z, %i);"), "[pole, 2]");
    assert_eq!(eval(&mut e, "singularity(exp(1/z), z, 0);"), "[essential, 0]");
    assert_eq!(eval(&mut e, "singularity((z^2-1)/(z-1), z, 1);"), "[removable, 0]");
    assert_eq!(eval(&mut e, "cauchy_integral(exp(z), z, 0);"), "1");
    assert_eq!(eval(&mut e, "cauchy_integral(exp(z), z, 0, 2);"), "1/2");
}

#[test]
fn riemann_sphere_continuity_and_series_alias() {
    let mut e = Engine::new();
    assert_eq!(eval(&mut e, "riemann_sphere(0);"), "[0, 0, -1]");
    assert_eq!(eval(&mut e, "riemann_sphere(1+%i);"), "[2/3, 2/3, 1/3]");
    assert_eq!(eval(&mut e, "continuous(z^2, z, 2);"), "true");
    assert_eq!(eval(&mut e, "continuous(1/z, z, 0);"), "false");
    assert_eq!(eval(&mut e, "complex_power(1+%i, 2);"), "2*%i");
    assert_eq!(eval(&mut e, "series(exp(z), z, 0, 3);"), "z^3/6 + z^2/2 + z + 1");
}

#[test]
fn mobius_and_joukowsky_formulas() {
    let mut e = Engine::new();
    assert_eq!(eval(&mut e, "mobius(1, 2, 3, 4, z);"), "(z + 2)/(3*z + 4)");
    assert_eq!(eval(&mut e, "joukowsky(z);"), "z + z^-1");
    let inverse = eval(&mut e, "joukowsky_inverse(w);");
    assert!(inverse.contains("sqrt(w^2/4 - 1)"), "{inverse}");
    assert_eq!(eval(&mut e, "flow_around_circle(1, 1);"), "z + z^-1");
}

fn plot(engine: &mut Engine, input: &str) -> PlotSpec {
    let response = engine.evaluate(input);
    if let Some(error) = response.error {
        panic!("{input}: {error}");
    }
    response
        .outputs
        .into_iter()
        .find_map(|o| o.plot)
        .unwrap_or_else(|| panic!("{input}: no plot output"))
}

#[test]
fn complex_analysis_plots() {
    let mut e = Engine::new();
    let PlotSpec::Plot2D(coloring) =
        plot(&mut e, "domain_coloring(z^2, [x, -2, 2], [y, -2, 2], [40, 30]);")
    else {
        panic!("expected 2D domain coloring");
    };
    let density = coloring.density.expect("domain coloring density");
    assert_eq!(density.width, 40);
    assert_eq!(density.height, 30);
    assert_eq!(density.rgba.len(), 40 * 30 * 4);
    assert!(density.rgba.chunks_exact(4).any(|p| p[..3] != [24, 25, 30]));

    let PlotSpec::Plot2D(fractal) =
        plot(&mut e, "mandelbrot_plot([x, -2, 0.5], [y, -1, 1], 30);")
    else {
        panic!("expected Mandelbrot plot");
    };
    assert!(fractal.density.is_some());

    let PlotSpec::Plot2D(julia) =
        plot(&mut e, "julia_plot(-0.4+0.6*%i, [x, -1.5, 1.5], [y, -1.5, 1.5], 30);")
    else {
        panic!("expected Julia plot");
    };
    assert!(julia.density.is_some());

    let PlotSpec::Plot3D(landscape) =
        plot(&mut e, "analytic_landscape(z^2, [x, -2, 2], [y, -2, 2]);")
    else {
        panic!("expected analytic landscape");
    };
    assert!(!landscape.meshes.is_empty());
    assert!(!landscape.meshes[0].triangles.is_empty());

    let PlotSpec::Plot2D(mapping) =
        plot(&mut e, "conformal_map(z^2, [x, -1, 1], [y, -1, 1], 5);")
    else {
        panic!("expected conformal map");
    };
    assert!(!mapping.curves.is_empty());
    assert!(mapping.curves.iter().any(|c| !c.segments.is_empty()));
}
