//! End-to-end compatibility checks against the installed Maxima 5.x command-line binary.
//!
//! Each case is evaluated by MathCraft's Rust engine and by `maxima --very-quiet --no-init`. The
//! two expressions are then handed back to Maxima itself, which decides whether they are
//! equivalent (using `is(equal(...))`, falling back to `ratsimp(trigreduce(mc - mx)) = 0` for
//! scalar expressions). If Maxima is not installed the test skips cleanly.

use std::io::Write;
use std::process::{Command, Stdio};

use mathcraft_cas::Engine;

struct Case {
    name: &'static str,
    setup: &'static str,
    input: &'static str,
}

fn cases() -> Vec<Case> {
    vec![
        // Arithmetic and exact numbers
        Case {
            name: "integer arithmetic",
            setup: "",
            input: "2+3*4",
        },
        Case {
            name: "rational arithmetic",
            setup: "",
            input: "1/3+1/6",
        },
        Case {
            name: "rational simplify",
            setup: "",
            input: "(2/3)/(4/5)",
        },
        Case {
            name: "powers",
            setup: "",
            input: "2^10",
        },
        Case {
            name: "negative powers",
            setup: "",
            input: "2^-3",
        },
        Case {
            name: "sqrt perfect square",
            setup: "",
            input: "sqrt(16)",
        },
        Case {
            name: "sqrt extraction",
            setup: "",
            input: "sqrt(8)",
        },
        Case {
            name: "factorial",
            setup: "",
            input: "10!",
        },
        Case {
            name: "percent pi",
            setup: "",
            input: "%pi",
        },
        Case {
            name: "float conversion",
            setup: "",
            input: "float(%pi)",
        },
        // Simplification and expansion
        Case {
            name: "like terms",
            setup: "",
            input: "2*x+3*x",
        },
        Case {
            name: "distribute expand",
            setup: "",
            input: "expand((x+1)^2)",
        },
        Case {
            name: "expand cubic",
            setup: "",
            input: "expand((x+1)^3)",
        },
        Case {
            name: "cancel powers",
            setup: "",
            input: "x^2/x",
        },
        Case {
            name: "expand product",
            setup: "",
            input: "expand((x+y)*(x-y))",
        },
        Case {
            name: "cancel rational",
            setup: "",
            input: "ratsimp(1/x+1/y)",
        },
        Case {
            name: "ratsimp sum",
            setup: "",
            input: "ratsimp(1/(x+1)+1/(x+2))",
        },
        Case {
            name: "numerator",
            setup: "",
            input: "num((x+1)/(x-1))",
        },
        Case {
            name: "denominator",
            setup: "",
            input: "denom((x+1)/(x-1))",
        },
        Case {
            name: "factor difference of squares",
            setup: "",
            input: "factor(x^2-1)",
        },
        Case {
            name: "factor common factor",
            setup: "",
            input: "factor(2*x+2)",
        },
        Case {
            name: "factor cubic",
            setup: "",
            input: "factor(x^3-6*x^2+11*x-6)",
        },
        Case {
            name: "coefficient",
            setup: "",
            input: "coeff(x^3+2*x^2+3*x+4,x,2)",
        },
        Case {
            name: "degree",
            setup: "",
            input: "hipow(x^3+2*x^2+3*x+4,x)",
        },
        // Trigonometry
        Case {
            name: "sin pi/2 exact",
            setup: "",
            input: "sin(%pi/2)",
        },
        Case {
            name: "cos pi exact",
            setup: "",
            input: "cos(%pi)",
        },
        Case {
            name: "sin 2pi exact",
            setup: "",
            input: "sin(2*%pi)",
        },
        Case {
            name: "tan zero",
            setup: "",
            input: "tan(0)",
        },
        Case {
            name: "trigsimp pythagorean",
            setup: "",
            input: "trigsimp(sin(x)^2+cos(x)^2)",
        },
        Case {
            name: "trigsimp complement",
            setup: "",
            input: "trigsimp(1-sin(x)^2)",
        },
        Case {
            name: "trigexpand double angle",
            setup: "",
            input: "trigexpand(sin(2*x))",
        },
        Case {
            name: "trigexpand sum",
            setup: "",
            input: "trigexpand(cos(x+y))",
        },
        Case {
            name: "trigexpand triple angle",
            setup: "",
            input: "trigexpand(sin(3*x))",
        },
        // Differentiation
        Case {
            name: "diff power",
            setup: "",
            input: "diff(x^3,x)",
        },
        Case {
            name: "diff product",
            setup: "",
            input: "diff(sin(x)*x,x)",
        },
        Case {
            name: "diff chain",
            setup: "",
            input: "diff(exp(x^2),x)",
        },
        Case {
            name: "diff cos chain",
            setup: "",
            input: "diff(cos(2*x),x)",
        },
        Case {
            name: "diff log",
            setup: "",
            input: "diff(log(x),x)",
        },
        Case {
            name: "diff quotient",
            setup: "",
            input: "diff(x/(x+1),x)",
        },
        Case {
            name: "second derivative",
            setup: "",
            input: "diff(x^4,x,2)",
        },
        // Integration
        Case {
            name: "integrate power",
            setup: "",
            input: "integrate(x^2,x)",
        },
        Case {
            name: "integrate polynomial",
            setup: "",
            input: "integrate(2*x+3,x)",
        },
        Case {
            name: "integrate sin linear",
            setup: "",
            input: "integrate(sin(2*x),x)",
        },
        Case {
            name: "integrate exp",
            setup: "",
            input: "integrate(exp(2*x),x)",
        },
        Case {
            name: "integrate reciprocal",
            setup: "",
            input: "integrate(1/x,x)",
        },
        Case {
            name: "integrate definite",
            setup: "",
            input: "integrate(sin(x),x,0,%pi)",
        },
        Case {
            name: "integrate by parts",
            setup: "",
            input: "integrate(x*sin(x),x)",
        },
        Case {
            name: "integrate by parts twice",
            setup: "",
            input: "integrate(x^2*sin(x),x)",
        },
        Case {
            name: "integrate x exp",
            setup: "",
            input: "integrate(x*exp(x),x)",
        },
        // Limits and series
        Case {
            name: "limit sinx/x",
            setup: "",
            input: "limit(sin(x)/x,x,0)",
        },
        Case {
            name: "limit rational",
            setup: "",
            input: "limit((x^2-1)/(x-1),x,1)",
        },
        Case {
            name: "limit lhopital",
            setup: "",
            input: "limit((1-cos(x))/x^2,x,0)",
        },
        Case {
            name: "limit at infinity",
            setup: "",
            input: "limit((2*x^2+3*x)/(x^2-1),x,inf)",
        },
        Case {
            name: "taylor sin",
            setup: "",
            input: "taylor(sin(x),x,0,5)",
        },
        Case {
            name: "taylor exp",
            setup: "",
            input: "taylor(exp(x),x,0,4)",
        },
        // Solve
        Case {
            name: "solve linear",
            setup: "",
            input: "solve(2*x+3=7,x)",
        },
        Case {
            name: "solve quadratic",
            setup: "",
            input: "solve(x^2-4=0,x)",
        },
        Case {
            name: "solve quadratic fraction",
            setup: "",
            input: "solve(x^2-5*x+6=0,x)",
        },
        Case {
            name: "solve cubic rational roots",
            setup: "",
            input: "solve(x^3-6*x^2+11*x-6=0,x)",
        },
        Case {
            name: "solve quadratic irrational",
            setup: "",
            input: "solve(x^2-2=0,x)",
        },
        // Matrices
        Case {
            name: "determinant 2x2",
            setup: "",
            input: "determinant(matrix([1,2],[3,4]))",
        },
        Case {
            name: "inverse 2x2",
            setup: "",
            input: "invert(matrix([1,2],[3,4]))",
        },
        Case {
            name: "transpose 2x2",
            setup: "",
            input: "transpose(matrix([1,2],[3,4]))",
        },
        Case {
            name: "matrix elementwise product",
            setup: "",
            input: "matrix([1,2],[3,4])*matrix([5,6],[7,8])",
        },
        Case {
            name: "matrix dot product",
            setup: "",
            input: "matrix([1,2],[3,4]) . matrix([5,6],[7,8])",
        },
        Case {
            name: "matrix sum",
            setup: "",
            input: "matrix([1,2],[3,4])+matrix([1,1],[1,1])",
        },
        // Lists and sequences
        Case {
            name: "list literal",
            setup: "",
            input: "[1,2,3]",
        },
        Case {
            name: "list length",
            setup: "",
            input: "length([a,b,c])",
        },
        Case {
            name: "list first",
            setup: "",
            input: "first([1,2,3])",
        },
        Case {
            name: "list last",
            setup: "",
            input: "last([1,2,3])",
        },
        Case {
            name: "list rest",
            setup: "",
            input: "rest([1,2,3])",
        },
        Case {
            name: "list reverse",
            setup: "",
            input: "reverse([1,2,3])",
        },
        Case {
            name: "list append",
            setup: "",
            input: "append([1,2],[3,4])",
        },
        Case {
            name: "list makelist",
            setup: "",
            input: "makelist(k^2,k,1,5)",
        },
        Case {
            name: "finite sum",
            setup: "",
            input: "sum(k^2,k,1,10)",
        },
        Case {
            name: "finite product",
            setup: "",
            input: "product(k,k,1,5)",
        },
        // Rounding and more calculus
        Case {
            name: "abs negative",
            setup: "",
            input: "abs(-3)",
        },
        Case {
            name: "floor positive",
            setup: "",
            input: "floor(7/2)",
        },
        Case {
            name: "floor negative",
            setup: "",
            input: "floor(-7/2)",
        },
        Case {
            name: "ceiling negative",
            setup: "",
            input: "ceiling(-7/2)",
        },
        Case {
            name: "sqrt extraction 18",
            setup: "",
            input: "sqrt(18)",
        },
        Case {
            name: "diff tan",
            setup: "",
            input: "diff(tan(x),x)",
        },
        Case {
            name: "integrate cos linear",
            setup: "",
            input: "integrate(cos(3*x),x)",
        },
        Case {
            name: "integrate quartic",
            setup: "",
            input: "integrate(x^3,x)",
        },
        Case {
            name: "limit cubic factor",
            setup: "",
            input: "limit((x^3-1)/(x-1),x,1)",
        },
        Case {
            name: "taylor cos",
            setup: "",
            input: "taylor(cos(x),x,0,6)",
        },
        Case {
            name: "determinant 3x3",
            setup: "",
            input: "determinant(matrix([1,2,3],[0,1,4],[5,6,0]))",
        },
        Case {
            name: "matrix scalar product",
            setup: "",
            input: "2*matrix([1,2],[3,4])",
        },
        Case {
            name: "vector dot product",
            setup: "",
            input: "[1,2,3] . [4,5,6]",
        },
        Case {
            name: "factor repeated root",
            setup: "",
            input: "factor(x^2+2*x+1)",
        },
        Case {
            name: "ratsimp polynomial fraction",
            setup: "",
            input: "ratsimp((x^2+2*x+1)/(x+1))",
        },
        // Number theory helpers
        Case {
            name: "gcd",
            setup: "",
            input: "gcd(12,18)",
        },
        Case {
            name: "mod positive",
            setup: "",
            input: "mod(17,5)",
        },
        Case {
            name: "mod negative",
            setup: "",
            input: "mod(-1,3)",
        },
        // Variables, user functions and substitution
        Case {
            name: "variable assignment",
            setup: "a:5$",
            input: "a^2+1",
        },
        Case {
            name: "user function",
            setup: "f(x):=x^2+1$",
            input: "f(3)",
        },
        Case {
            name: "user function derivative",
            setup: "f(x):=x^2+1$",
            input: "diff(f(x),x)",
        },
        Case {
            name: "subst equation",
            setup: "",
            input: "subst(x=2,x^2+3*x)",
        },
        Case {
            name: "subst positional",
            setup: "",
            input: "subst(2,x,x^2+3*x)",
        },
        Case {
            name: "ev substitution",
            setup: "",
            input: "ev(x^2+3*x,x=2)",
        },
        // Systems of equations
        Case {
            name: "solve linear system",
            setup: "",
            input: "solve([x+y=3,x-y=1],[x,y])",
        },
        Case {
            name: "solve nonlinear system",
            setup: "",
            input: "solve([x+y=3,x*y=2],[x,y])",
        },
        Case {
            name: "solve three-variable system",
            setup: "",
            input: "solve([x+y+z=6,x-y=2,y+z=5],[x,y,z])",
        },
        Case {
            name: "solve nonlinear two-variable system",
            setup: "",
            input: "solve([x^2+y^2=25,x*y=12],[x,y])",
        },
        Case {
            name: "solve nonlinear repeated resultant",
            setup: "",
            input: "solve([x^2+y^2=10,x^2-y^2=2],[x,y])",
        },
        Case {
            name: "solve nonlinear curve intersection",
            setup: "",
            input: "solve([x^2+y^2=4,y=x^2-2],[x,y])",
        },
        Case {
            name: "solve polynomial with symbolic parameter",
            setup: "",
            input: "solve(x^2+y^2=4,y)",
        },
        Case {
            name: "solve circle as function of x",
            setup: "",
            input: "solve(x^2+y^2=0.5,y)",
        },
        // Linear algebra and transforms
        Case {
            name: "rank of singular matrix",
            setup: "",
            input: "rank(matrix([1,2,3],[2,4,6],[0,1,1]))",
        },
        Case {
            name: "identity matrix",
            setup: "",
            input: "ident(4)",
        },
        Case {
            name: "characteristic polynomial",
            setup: "",
            input: "charpoly(matrix([1,2],[3,4]),lambda)",
        },
        Case {
            name: "laplace polynomial",
            setup: "",
            input: "laplace(t^2,t,s)",
        },
        Case {
            name: "laplace trig",
            setup: "",
            input: "laplace(sin(2*t),t,s)",
        },
        Case {
            name: "laplace linear combination",
            setup: "",
            input: "laplace(3*t^2+2*cos(4*t),t,s)",
        },
        Case {
            name: "laplace exponential",
            setup: "",
            input: "laplace(exp(-t),t,s)",
        },
        Case {
            name: "iterated partial derivative",
            setup: "",
            input: "diff(diff(x^2*y^3,x),y)",
        },
        Case {
            name: "factor difference of squares",
            setup: "",
            input: "factor(x^2-y^2)",
        },
        Case {
            name: "factor scaled difference of squares",
            setup: "",
            input: "factor(4*x^2-9*y^2)",
        },
        // Differential equations
        Case {
            name: "ode2 first-order linear homogeneous",
            setup: "MAXIMA:load(ode2)$",
            input: "ode2('diff(y,x)=x*y,y,x)",
        },
        Case {
            name: "ode2 first-order linear inhomogeneous",
            setup: "MAXIMA:load(ode2)$",
            input: "ode2('diff(y,x)+2*y=exp(x),y,x)",
        },
        Case {
            name: "ode2 first-order pure integration",
            setup: "MAXIMA:load(ode2)$",
            input: "ode2('diff(y,x)=x^2,y,x)",
        },
        Case {
            name: "ode2 separable implicit",
            setup: "MAXIMA:load(ode2)$",
            input: "ode2('diff(y,x)=y^2,y,x)",
        },
        Case {
            name: "ode2 second-order distinct roots",
            setup: "MAXIMA:load(ode2)$",
            input: "ode2('diff(y,x,2)-3*'diff(y,x)+2*y=0,y,x)",
        },
        Case {
            name: "ode2 second-order repeated root",
            setup: "MAXIMA:load(ode2)$",
            input: "ode2('diff(y,x,2)-2*'diff(y,x)+y=0,y,x)",
        },
        Case {
            name: "ode2 second-order trigonometric",
            setup: "MAXIMA:load(ode2)$",
            input: "ode2('diff(y,x,2)+y=0,y,x)",
        },
        Case {
            name: "ode2 second-order direct integration",
            setup: "MAXIMA:load(ode2)$",
            input: "ode2('diff(y,x,2)=2*x,y,x)",
        },
        // Complex numbers and complex analysis
        Case {
            name: "complex real part",
            setup: "",
            input: "realpart(3+4*%i)",
        },
        Case {
            name: "complex imaginary part",
            setup: "",
            input: "imagpart(3+4*%i)",
        },
        Case {
            name: "complex conjugate",
            setup: "",
            input: "conjugate(3+4*%i)",
        },
        Case {
            name: "complex modulus",
            setup: "",
            input: "abs(3+4*%i)",
        },
        Case {
            name: "complex principal argument",
            setup: "",
            input: "carg(1+%i)",
        },
        Case {
            name: "complex exponential identity",
            setup: "",
            input: "exp(%i*%pi/2)",
        },
        Case {
            name: "complex principal logarithm",
            setup: "",
            input: "log(-1)",
        },
        Case {
            name: "complex residue simple pole",
            setup: "",
            input: "residue(1/(z^2+1),z,%i)",
        },
        Case {
            name: "complex residue higher pole",
            setup: "",
            input: "residue(exp(z)/z^3,z,0)",
        },
        Case {
            name: "complex limit removable singularity",
            setup: "",
            input: "limit((z^2+1)/(z-%i),z,%i)",
        },
    ]
}

fn maxima_available() -> bool {
    Command::new("maxima")
        .arg("--version")
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .is_ok_and(|status| status.success())
}

fn run_maxima(script: &str) -> Result<String, String> {
    let mut child = Command::new("maxima")
        .args(["--very-quiet", "--no-init"])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| format!("could not start maxima: {e}"))?;
    {
        let stdin = child
            .stdin
            .as_mut()
            .ok_or_else(|| "maxima stdin unavailable".to_string())?;
        stdin
            .write_all(script.as_bytes())
            .map_err(|e| format!("could not write maxima script: {e}"))?;
    }
    drop(child.stdin.take());
    let output = child
        .wait_with_output()
        .map_err(|e| format!("maxima failed: {e}"))?;
    let stdout = String::from_utf8_lossy(&output.stdout).to_string();
    let stderr = String::from_utf8_lossy(&output.stderr).to_string();
    if !output.status.success() && stdout.trim().is_empty() {
        return Err(format!("maxima exited with {}: {stderr}", output.status));
    }
    Ok(stdout)
}

fn marked(stdout: &str, marker: &str) -> Option<String> {
    for line in stdout.lines() {
        if let Some(rest) = line.strip_prefix(marker) {
            let value = rest.trim().trim_end_matches('$').trim();
            if !value.is_empty() {
                return Some(value.to_string());
            }
        }
    }
    None
}

fn maxima_value(setup: &str, input: &str) -> Result<String, String> {
    let mut script = String::from("display2d:false$\nlinel:100000$\n");
    if !setup.is_empty() {
        script.push_str(setup);
        if !setup.trim_end().ends_with('$') && !setup.trim_end().ends_with(';') {
            script.push('$');
        }
        script.push('\n');
    }
    script.push_str(&format!(
        "print(\"__MATHCRAFT_VALUE__\", string({input}))$\n"
    ));
    let stdout = run_maxima(&script)?;
    marked(&stdout, "__MATHCRAFT_VALUE__")
        .ok_or_else(|| format!("maxima produced no value.\nstdout:\n{stdout}"))
}

fn maxima_verdict(setup: &str, mathcraft: &str, maxima: &str) -> Result<String, String> {
    let mut script = String::from("display2d:false$\nlinel:100000$\n");
    if !setup.is_empty() {
        script.push_str(setup);
        if !setup.trim_end().ends_with('$') && !setup.trim_end().ends_with(';') {
            script.push('$');
        }
        script.push('\n');
    }
    script.push_str(&format!(
        "mc: {mathcraft}$\nmx: {maxima}$\n\
if is(equal(mc, mx)) = true then print(\"__MATHCRAFT_VERDICT__\", \"true\") \
else if listp(mc) or matrixp(mc) or listp(mx) or matrixp(mx) then print(\"__MATHCRAFT_VERDICT__\", \"false\") \
else if is(equal(ratsimp(trigreduce(mc - mx)), 0)) = true then print(\"__MATHCRAFT_VERDICT__\", \"true\") \
else print(\"__MATHCRAFT_VERDICT__\", \"false\")$\n"
    ));
    let stdout = run_maxima(&script)?;
    marked(&stdout, "__MATHCRAFT_VERDICT__")
        .ok_or_else(|| format!("maxima produced no verdict.\nstdout:\n{stdout}"))
        .map(|v| v.split_whitespace().next().unwrap_or("").to_string())
}

fn mathcraft_value(setup: &str, input: &str) -> Result<String, String> {
    let mut engine = Engine::new();
    if !setup.is_empty() {
        let r = engine.evaluate(setup);
        if let Some(error) = r.error {
            return Err(format!("mathcraft setup failed: {error}"));
        }
    }
    let r = engine.evaluate(input);
    if let Some(error) = r.error {
        return Err(format!("mathcraft failed: {error}"));
    }
    r.outputs
        .last()
        .map(|o| o.text.clone())
        .ok_or_else(|| "mathcraft produced no output".to_string())
}

fn maxima_supports_trigsimp() -> bool {
    let script = "display2d:false$\nprint(\"__MATHCRAFT_TRIGSIMP__\", string(trigsimp(sin(x)^2+cos(x)^2)))$\n";
    run_maxima(script)
        .ok()
        .and_then(|stdout| marked(&stdout, "__MATHCRAFT_TRIGSIMP__"))
        .is_some_and(|value| value == "1")
}

#[test]
fn find_root_against_maxima() {
    if !maxima_available() {
        eprintln!("SKIPPED: maxima executable not found");
        return;
    }
    let input = "find_root(x^2-2,x,1,2)";
    let mc = mathcraft_value("", input).expect("mathcraft find_root");
    let mx = maxima_value("", input).expect("maxima find_root");
    let mc_value: f64 = mc.trim().parse().expect("numeric mathcraft result");
    let mx_value: f64 = mx.trim().parse().expect("numeric maxima result");
    assert!(
        (mc_value - mx_value).abs() < 1e-10,
        "find_root mismatch: mathcraft={mc_value} maxima={mx_value}"
    );
}

fn normalize_equation_list(text: &str) -> String {
    let trimmed = text.trim();
    if trimmed.starts_with('[') && trimmed.ends_with(']') && trimmed.contains('=') {
        let inner = &trimmed[1..trimmed.len() - 1];
        let mut parts = Vec::new();
        let mut depth = 0i32;
        let mut current = String::new();
        for ch in inner.chars() {
            match ch {
                '[' | '(' | '{' => {
                    depth += 1;
                    current.push(ch);
                }
                ']' | ')' | '}' => {
                    depth -= 1;
                    current.push(ch);
                }
                ',' if depth == 0 => {
                    parts.push(current.trim().to_string());
                    current.clear();
                }
                _ => current.push(ch),
            }
        }
        if !current.trim().is_empty() {
            parts.push(current.trim().to_string());
        }
        parts.sort();
        return format!("[{}]", parts.join(", "));
    }
    trimmed.to_string()
}

#[test]
fn e2e_against_maxima() {
    if !maxima_available() {
        eprintln!("SKIPPED: maxima executable not found");
        return;
    }
    let has_trigsimp = maxima_supports_trigsimp();
    let mut failures = Vec::new();
    let mut passed = 0usize;
    let mut skipped = 0usize;
    for case in cases() {
        if !has_trigsimp && case.input.contains("trigsimp(") {
            skipped += 1;
            continue;
        }
        let (mc_setup, mx_setup) = if let Some(rest) = case.setup.strip_prefix("MAXIMA:") {
            ("", rest)
        } else {
            (case.setup, case.setup)
        };
        let mc = match mathcraft_value(mc_setup, case.input) {
            Ok(v) => v,
            Err(error) => {
                failures.push(format!("{}: {error}", case.name));
                continue;
            }
        };
        let mx = match maxima_value(mx_setup, case.input) {
            Ok(v) => v,
            Err(error) => {
                failures.push(format!("{}: {error}", case.name));
                continue;
            }
        };
        let mc_cmp = normalize_equation_list(&mc);
        let mx_cmp = normalize_equation_list(&mx);
        match maxima_verdict(mx_setup, &mc_cmp, &mx_cmp) {
            Ok(verdict) if verdict == "true" => passed += 1,
            Ok(verdict) => failures.push(format!(
                "{}: {} != {}\n  input:    {}\n  mathcraft: {}\n  maxima:    {}\n  verdict:  {}",
                case.name, mc, mx, case.input, mc, mx, verdict
            )),
            Err(error) => failures.push(format!(
                "{}: verdict failed: {error}\n  mathcraft: {}\n  maxima: {}",
                case.name, mc, mx
            )),
        }
    }
    if !failures.is_empty() {
        panic!(
            "{} of {} Maxima compatibility cases failed:\n\n{}",
            failures.len(),
            failures.len() + passed,
            failures.join("\n\n")
        );
    }
    if skipped > 0 {
        eprintln!(
            "{passed} Maxima compatibility cases passed ({skipped} skipped: maxima lacks trigsimp)"
        );
    } else {
        eprintln!("{passed} Maxima compatibility cases passed");
    }
}
