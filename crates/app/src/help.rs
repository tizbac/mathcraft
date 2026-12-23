//! Embedded command reference shown inside the MathCraft window.

use craft::egui::{Align, CornerRadius, Frame, Layout, Margin, RichText, ScrollArea, Stroke, Ui};
use craft::theme::Variant;
use craft::ui::buttons::Button;
use craft::ui::contract::{Bind, Props as _, Show as _, Sizing};
use craft::ui::text::TextField;

use crate::app::Palette;

pub struct HelpEntry {
    pub signature: &'static str,
    pub description: &'static str,
    pub example: &'static str,
}

pub struct HelpSection {
    pub title: &'static str,
    pub summary: &'static str,
    pub entries: &'static [HelpEntry],
}

macro_rules! entry {
    ($sig:expr, $desc:expr, $ex:expr) => {
        HelpEntry {
            signature: $sig,
            description: $desc,
            example: $ex,
        }
    };
}

pub const SECTIONS: &[HelpSection] = &[
    HelpSection {
        title: "Notebook & interface",
        summary: "How inputs are evaluated and how notebooks are managed. Statements end with `;` or `$`.",
        entries: &[
            entry!(
                "expr;   /   expr$",
                "Evaluate a statement. `;` displays the result; `$` suppresses output. Several statements may share one cell.",
                "diff(x^2, x); integrate(x, x);"
            ),
            entry!(
                "%",
                "Previous result from the current kernel.",
                "solve(x^2 - 4 = 0, x); %[1];"
            ),
            entry!(
                "name : value",
                "Assign a value to a variable. Assignments can refer to earlier variables and expressions.",
                "a : 3; f : a*x^2;"
            ),
            entry!(
                "f(x, y) := expression",
                "Define a user function with one or more parameters. Call it like a built-in function.",
                "f(x) := x^3 - 2*x; f(2);"
            ),
            entry!(
                "kill(name, ...)   /   kill(all)   /   reset()",
                "Remove variables or functions. `kill(all)`, `kill()` and `reset()` clear the whole kernel; `kill([a, b])` also accepts a list of names.",
                "kill(a); reset();"
            ),
            entry!(
                "Notebook controls",
                "Ctrl+Enter runs the focused input cell. Run all evaluates top to bottom; Restart kernel clears bindings. Notebooks auto-save locally, import/export as `.mthc` JSON, export to PDF (with typeset math and plots), export as Markdown, and copy as standalone LaTeX source. Markdown cells support headings, lists, code fences, inline `$...$` and display `$$...$$` formulas.",
                "Write **Markdown** and $x^2 + \\sin(x)$ in a Markdown cell."
            ),
            entry!(
                "Plot interaction",
                "2D plots: drag to pan, Shift+scroll to zoom, hover for coordinates, or use the Reset, Box zoom and Uniform buttons. 3D plots: drag to rotate, Shift+scroll to zoom, or press Reset. Double-click also resets. Multiple plot commands in the same cell overlay when they have the same dimension, with distinct colors and typeset legend entries; mixed 2D/3D plots remain separate. Right-click a result block to copy its code or LaTeX, or plot it in 2D/3D.",
                "plot2d([sin(x), cos(x)], [x, -6, 6]);"
            ),
        ],
    },
    HelpSection {
        title: "Numbers, syntax & built-in functions",
        summary: "Exact rationals, floating point, constants, operators and elementary functions.",
        entries: &[
            entry!(
                "Numbers & operators",
                "Integers, rationals such as `1/3`, decimals, `+`, `-`, `*`, `/`, `^` (or `**`), implicit multiplication like `2x`, and postfix factorial `!`.",
                "2^10 + 3!; sqrt(8);"
            ),
            entry!(
                "%pi / pi, %e / e, %i, inf, minf",
                "Mathematical constants: pi, Euler's number, imaginary unit, positive and negative infinity. pi/e also work without the leading percent sign.",
                "sin(%pi/2); float(%pi);"
            ),
            entry!(
                "sqrt(x), abs(x), exp(x), log(x) / ln(x)",
                "Square root, absolute value, exponential and natural logarithm. Exact simplifications are applied where possible.",
                "sqrt(x^2); log(exp(3));"
            ),
            entry!(
                "sin(x), cos(x), tan(x), asin/arcsin, acos/arccos, atan/arctan",
                "Trigonometric and inverse trigonometric functions. Exact special angles in terms of %pi are simplified.",
                "sin(%pi/6); cos(2*x);"
            ),
            entry!(
                "sinh(x), cosh(x), tanh(x)",
                "Hyperbolic functions.",
                "diff(tanh(x), x);"
            ),
            entry!(
                "floor(x), ceiling(x) / ceil(x), round(x)",
                "Rounding and floor/ceiling functions (also supported numerically in plot expressions).",
                "floor(7/2); ceiling(2.1);"
            ),
            entry!(
                "float(expr) / numer(expr) / bfloat(expr)",
                "Convert exact values and numeric expressions to floating point.",
                "float(%pi); float(sqrt(2));"
            ),
            entry!(
                "equation: lhs = rhs",
                "Equation syntax; used by solve, implicit plots, substitution and equation inspection.",
                "solve(x^2 - 4 = 0, x);"
            ),
            entry!(
                "[a, b, c]",
                "List literal; lists are used by functions, plots and matrix/list commands.",
                "sum(k, k, 1, 4);"
            ),
        ],
    },
    HelpSection {
        title: "Algebra & simplification",
        summary: "Expansion, factoring, rational and trigonometric simplification, substitution and inspection.",
        entries: &[
            entry!(
                "expand(expr)   /   multthru(expr)   /   distrib(expr)",
                "Expand products and powers into a sum of terms.",
                "expand((x + 1)^3);"
            ),
            entry!(
                "factor(expr)",
                "Factor univariate polynomials over the rationals, including repeated rational roots, and factor multivariate differences of squares.",
                "factor(x^3 - 6*x^2 + 11*x - 6); factor(4*x^2 - 9*y^2);"
            ),
            entry!(
                "simplify(expr)",
                "Apply canonical simplification and combine like terms.",
                "simplify((x^2 - 1)/(x - 1));"
            ),
            entry!(
                "ratsimp(expr)   /   fullratsimp(expr)   /   radcan(expr)   /   together(expr)",
                "Combine rational expressions over a common denominator and simplify.",
                "ratsimp(1/x + 1/y);"
            ),
            entry!(
                "trigsimp(expr)   /   trigexpand(expr)",
                "Simplify trigonometric identities or expand multiple-angle and sum identities.",
                "trigsimp(sin(x)^2 + cos(x)^2); trigexpand(sin(2*x));"
            ),
            entry!(
                "num(expr) / numerator(expr)   and   denom(expr) / denominator(expr)",
                "Return the numerator or denominator of a rational expression.",
                "num((x + 1)/(x - 1)); denom((x + 1)/(x - 1));"
            ),
            entry!(
                "coeff(expr, var, n)",
                "Coefficient of `var^n` in a polynomial expression.",
                "coeff(x^3 + 2*x^2 + 3*x + 4, x, 2);"
            ),
            entry!(
                "degree(expr, var) / hipow(expr, var)",
                "Degree of a polynomial in a variable.",
                "degree(x^3 + 2*x^2 + 1, x);"
            ),
            entry!(
                "subst(eq, expr)   /   subst(value, var, expr)",
                "Substitute into an expression using an equation `var = value` or the three-argument form.",
                "subst(x = 2, x^2 + 1); subst(2, x, x^2 + 1);"
            ),
            entry!(
                "ev(expr, x = value, ...)   /   at(expr, x = value, ...)",
                "Evaluate/substitute one or more assignments and simplify.",
                "ev(x^2 + y, x = 2, y = 3);"
            ),
            entry!(
                "lhs(eq)   /   rhs(eq)",
                "Left- or right-hand side of an equation.",
                "lhs(2*x = 6); rhs(2*x = 6);"
            ),
            entry!(
                "gcd(a, b, ...)   /   lcm(a, b, ...)   /   mod(a, b)",
                "Integer greatest common divisor, least common multiple and modular remainder.",
                "gcd(12, 18); mod(17, 5);"
            ),
        ],
    },
    HelpSection {
        title: "Calculus & equations",
        summary: "Differentiation, integration, limits, Taylor series and polynomial solving.",
        entries: &[
            entry!(
                "diff(expr, var)   /   diff(expr, var, n)   /   diff(expr, x, y, ...)",
                "First or n-th derivative (n from 0 to 16), including mixed partial derivatives by listing several variables or variable/order pairs.",
                "diff(sin(x)*x, x); diff(x^4, x, 2); diff(x^2*y^3, x, y);"
            ),
            entry!(
                "integrate(expr, var)   /   integrate(expr, var, a, b)",
                "Indefinite antiderivative or definite integral from `a` to `b`. Powers of `a + b*cosh(x)` use the Appell F1 function `appell_f1(a, b1, b2, c, x, y)` when no elementary form exists.",
                "integrate(x^2, x); integrate(sin(x), x, 0, %pi); integrate(1/((7+cosh(x))^(1/4)), x);"
            ),
            entry!(
                "appell_f1(a, b1, b2, c, x, y)",
                "Appell hypergeometric function of two variables `F1`; also supports numerical evaluation and differentiation.",
                "appell_f1(1/2, 3/4, 1/4, 3/2, 1/4, 3/16);"
            ),
            entry!(
                "Ci(x)   /   Si(x)",
                "Cosine and sine integrals. `integrate(cos(e^x), x)` returns `Ci(e^x)` and `integrate(sin(e^x), x)` returns `Si(e^x)`.",
                "integrate(cos(e^x), x); integrate(sin(e^x), x);"
            ),
            entry!(
                "limit(expr, var, point)",
                "Limit as `var` approaches a finite value, `inf` or `minf`.",
                "limit(sin(x)/x, x, 0); limit((2*x^2+3*x)/(x^2-1), x, inf);"
            ),
            entry!(
                "taylor(expr, var, point, order)",
                "Taylor polynomial around `point` up to the requested non-negative order.",
                "taylor(sin(x), x, 0, 5);"
            ),
            entry!(
                "solve(eq, var)   /   solve([eq1, eq2, ...], [x, y, ...])",
                "Solve a single polynomial equation or a system of equations. Giving one equation and several variables expresses the last variable as a function of the others (for example a circle as upper/lower branches). Linear systems eliminate variables directly; nonlinear two-variable polynomial systems use exact resultants and verify every root. A single equation returns a list of equations; a system returns a list of solution lists.",
                "solve(x^2 + y^2 = 0.5, [x,y]); solve([x^2+y^2=25, x*y=12], [x,y]);"
            ),
            entry!(
                "nsolve(eq, var, guess)   /   find_root(eq, var, a, b)",
                "Numerically solve an equation with Newton iteration from a start guess or bisection on a bracketing interval. `nsolve` returns a list of equations; `find_root` returns a floating-point number.",
                "nsolve(cos(x)-x, x, 1); find_root(x^2-2, x, 1, 2);"
            ),
        ],
    },
    HelpSection {
        title: "Differential equations",
        summary: "Symbolic ordinary differential equations with Maxima-style `ode2` syntax. A leading quote before `diff` is accepted for Maxima compatibility.",
        entries: &[
            entry!(
                "ode2(eq, y, x)   /   dsolve(eq, y, x)   /   odesolve(eq, y, x)",
                "Solve a first-order linear equation `y' + P(x)y = Q(x)`, a first-order separable equation, a directly integrable second-order equation `y'' = f(x)`, or a homogeneous second-order constant-coefficient equation. Use `diff(y, x)` or `diff(y, x, 2)` (optionally quoted as `'diff(...)`). First-order constants use `%c`; second-order constants use `%k1` and `%k2`.",
                "ode2('diff(y,x)=x*y, y, x); ode2('diff(y,x)+2*y=exp(x), y, x);"
            ),
            entry!(
                "Second-order constant-coefficient ODEs",
                "Homogeneous equations `a*y'' + b*y' + c*y = 0` produce exponential solutions for distinct or repeated roots and sine/cosine solutions for complex roots. Directly integrable equations `y'' = f(x)` are integrated twice.",
                "ode2('diff(y,x,2)-3*'diff(y,x)+2*y=0, y, x); ode2('diff(y,x,2)+y=0, y, x);"
            ),
        ],
    },
    HelpSection {
        title: "Lists & iteration",
        summary: "List construction, finite sums and products, indexing and list operations.",
        entries: &[
            entry!(
                "makelist(expr, k, a, b)",
                "Build a list by evaluating `expr` for integer `k` from `a` to `b`.",
                "makelist(k^2, k, 1, 5);"
            ),
            entry!(
                "sum(expr, k, a, b)   /   product(expr, k, a, b)",
                "Finite symbolic sum or product over an integer range.",
                "sum(k^2, k, 1, 10); product(k, k, 1, 5);"
            ),
            entry!(
                "length(list)",
                "Number of items in a list (or rows in a matrix).",
                "length([3, 1, 4, 1, 5]);"
            ),
            entry!(
                "first(list) / last(list) / rest(list) / reverse(list)",
                "First item, last item, list without its first item, or reversed list.",
                "first([3, 1, 4]); rest([3, 1, 4]); reverse([3, 1, 4]);"
            ),
            entry!(
                "append(list1, list2, ...)",
                "Concatenate lists.",
                "append([1, 2], [3, 4]);"
            ),
            entry!(
                "part(list, i)",
                "1-based element of a list, or row of a matrix.",
                "part([10, 20, 30], 2);"
            ),
        ],
    },
    HelpSection {
        title: "Matrices & vectors",
        summary: "Matrix construction, arithmetic, determinants, transpose and inverse.",
        entries: &[
            entry!(
                "matrix([a, b], [c, d])",
                "Build a matrix from row lists. Rows must have equal lengths.",
                "matrix([1, 2], [3, 4]);"
            ),
            entry!(
                "matrix arithmetic",
                "`+` and `-` add/subtract equal-size matrices; scalar multiplication works with `*`; `*` or `.` between matrices multiplies them; `^n` gives a power and `^-1` the inverse.",
                "matrix([1,2],[3,4]) . matrix([5,6],[7,8]);"
            ),
            entry!(
                "determinant(M) / det(M)",
                "Determinant of a square matrix.",
                "determinant(matrix([1, 2], [3, 4]));"
            ),
            entry!(
                "transpose(M) / transpose_matrix(M)",
                "Matrix transpose.",
                "transpose(matrix([1, 2], [3, 4]));"
            ),
            entry!(
                "inverse(M) / invert(M)",
                "Inverse of a non-singular square matrix.",
                "inverse(matrix([1, 2], [3, 4]));"
            ),
            entry!(
                "vector / list products",
                "`.` also computes a dot product for two equal-length lists, and multiplies a matrix with a list vector.",
                "[1, 2, 3] . [4, 5, 6];"
            ),
            entry!(
                "trace(M)   /   rank(M) / matrix_rank(M)   /   ident(n) / identity(n)",
                "Matrix trace, exact rank via row reduction, and the n-by-n identity matrix (1 to 16).",
                "trace(matrix([1,2],[3,4])); rank(matrix([1,2],[2,4])); ident(3);"
            ),
            entry!(
                "charpoly(M, lambda)   /   eigenvalues(M) / eigvals(M)",
                "Characteristic polynomial det(M - lambda*I) and its roots as a list of eigenvalues.",
                "charpoly(matrix([1,2],[3,4]), lambda); eigenvalues(matrix([1,2],[3,4]));"
            ),
        ],
    },
    HelpSection {
        title: "Laplace transforms",
        summary: "Symbolic Laplace transforms for common functions and basic inverse transforms.",
        entries: &[
            entry!(
                "laplace(expr, t, s)",
                "Compute the Laplace transform of sums, constants, powers `t^n`, exponentials `exp(a*t+b)`, `sin`/`cos`/`sinh`/`cosh` of `a*t`, and products `t^n*exp(a*t+b)`.",
                "laplace(t^2, t, s); laplace(3*t^2 + 2*cos(4*t), t, s);"
            ),
            entry!(
                "ilaplace(expr, s, t)",
                "Compute inverse Laplace transforms for sums of `1/(a*s+b)^n`, `s/(s^2+A)` and `1/(s^2+A)` terms, including exponential, sine/cosine and hyperbolic forms.",
                "ilaplace(1/(s^2+4), s, t); ilaplace(s/(s+1), s, t);"
            ),
        ],
    },
    HelpSection {
        title: "Complex analysis",
        summary: "Complex arithmetic, principal branches, Cauchy-Riemann tests, contour integrals, residues, series, conformal maps and complex plots.",
        entries: &[
            entry!(
                "re(z) / realpart(z), im(z) / imagpart(z), conjugate(z) / conj(z), abs(z) / cabs(z), arg(z) / carg(z)",
                "Real and imaginary parts, complex conjugate, modulus and principal argument (in (-pi, pi]). Exact Gaussian rational arithmetic is simplified automatically; `%i` is the imaginary unit.",
                "(1+%i)*(1-%i); conjugate(3+4*%i); arg(1+%i);"
            ),
            entry!(
                "polar(z), rect(r, theta), complex(a, b), cis(theta)",
                "Convert between rectangular and polar forms. `polar(z)` returns `[modulus, argument]`; `rect(r, theta)` returns `r*(cos(theta) + i*sin(theta))`.",
                "polar(1+%i); rect(2, %pi/3); complex(2, -1);"
            ),
            entry!(
                "roots(z, n) / nthroots(z, n), allroots(poly[, z]) / complex_roots",
                "`roots` gives n-th roots using the principal argument; `allroots` finds all complex roots of a polynomial numerically using Durand-Kerner (Fundamental Theorem of Algebra).",
                "roots(1, 4); allroots(x^3 - 1);"
            ),
            entry!(
                "complex_parts(expr, z[, x, y]), cauchy_riemann(expr, z[, x, y]), analytic(expr, z) / holomorphic(expr, z), complex_diff(expr, z)",
                "Substitute z = x + i*y and split u + i*v; `cauchy_riemann` returns `[u_x - v_y, u_y + v_x]`; `analytic` returns true when both Cauchy-Riemann residuals vanish.",
                "complex_parts(z^2, z); cauchy_riemann(z^2, z); analytic(conjugate(z), z);"
            ),
            entry!(
                "contour_integral(expr, z, path) / complex_integral, winding_number(path, point)",
                "Numerically integrate a complex function along a path. Paths are `circle(center, radius)` (or `circle(center, radius, t0, t1)`), `segment(a, b)` and `polygon([p0, p1, ...])`. `winding_number` returns the path's winding number about a point.",
                "contour_integral(1/z, z, circle(0, 1)); winding_number(circle(0, 1), 0);"
            ),
            entry!(
                "residue(expr, z, point), laurent(expr, z, point, order), singularity(expr, z, point) / classify_singularity, cauchy_integral(expr, z, z0[, n])",
                "Compute residues and Laurent expansions (including negative powers), classify singularities as `[removable, 0]`, `[pole, order]` or `[essential, 0]`, and apply the Cauchy integral formula (nth derivative / n!).",
                "residue(1/(z^2+1), z, %i); laurent(exp(z)/z^3, z, 0, 3); singularity(exp(1/z), z, 0);"
            ),
            entry!(
                "riemann_sphere(z), riemann_sphere_inverse(X, Y, Z), complex_power(z, w) / cpow, continuous(expr, z, z0)",
                "Stereographic coordinates on the Riemann sphere, the principal complex power exp(w*log(z)), and a continuity check by comparing the limit with the value at a point.",
                "riemann_sphere(1+%i); complex_power(1+%i, 2); continuous((z^2-1)/(z-1), z, 1);"
            ),
            entry!(
                "mobius(a, b, c, d, z) / linear_fractional, mobius_inverse(a, b, c, d, w), joukowsky(z), joukowsky_inverse(w), joukowsky_airfoil(center, radius)",
                "Linear fractional transformations and the Joukowsky map z + 1/z together with their inverses, for conformal mapping and airfoil/potential-flow explorations.",
                "mobius(1, 2, 3, 4, z); joukowsky(z); joukowsky_airfoil(-0.1+0.1*%i, 1.1045);"
            ),
            entry!(
                "uniform_flow(U[, alpha]), flow_around_circle(U, R[, z]), complex_potential(U[, R])",
                "Complex potentials for uniform flow and uniform flow around a circular cylinder (with optional circulation added manually). Use `conformal_map` or `domain_coloring` to visualize them.",
                "uniform_flow(1); flow_around_circle(1, 1);"
            ),
            entry!(
                "domain_coloring(expr, [x, a, b], [y, c, d][, resolution]) / complex_plot, analytic_landscape(expr, [x, a, b], [y, c, d])",
                "Domain coloring colors the z-plane by phase (hue) and log|x| (brightness) to show zeros, poles and branch cuts; `analytic_landscape` plots the surface |f(z)| in 3D.",
                "domain_coloring(z^2, [x, -2, 2], [y, -2, 2]); analytic_landscape(z^2, [x, -2, 2], [y, -2, 2]);"
            ),
            entry!(
                "conformal_map(expr, [x, a, b], [y, c, d][, grid]), mandelbrot_plot([ranges][, iterations]), julia_plot(c[, ranges][, iterations])",
                "Map a Cartesian grid conformally under w = f(z); render the Mandelbrot set or a Julia set with escape-time coloring.",
                "conformal_map(z^2, [x, -1, 1], [y, -1, 1]); mandelbrot_plot(); julia_plot(-0.4+0.6*%i);"
            ),
        ],
    },
    HelpSection {
        title: "2D plotting",
        summary: "Interactive 2D figures persisted with the notebook. Multiple series share one figure and legend.",
        entries: &[
            entry!(
                "plot2d(expr_or_list, [x, a, b], [y, ymin, ymax])   /   plot",
                "Plot one or more explicit functions y = f(x). Pass `[f, g, ...]` for multiple curves; the optional y-range fixes vertical bounds. The range may also be written as `x, a, b` without brackets.",
                "plot2d([sin(x), cos(x), x/4], [x, -6, 6]);"
            ),
            entry!(
                "implicit_plot(equation, [x, a, b], [y, c, d])   /   plot_implicit",
                "Draw the zero set of an equation or expression in the x-y box.",
                "implicit_plot(x^2 + y^2 = 4, [x, -3, 3], [y, -3, 3]);"
            ),
            entry!(
                "contour_plot(expr, [x, a, b], [y, c, d], levels)",
                "Draw level curves. `levels` is optional: a count from 2 to 40, or a list such as `[-2, 0, 2]`.",
                "contour_plot(x^2 - y^2, [x, -3, 3], [y, -3, 3], 7);"
            ),
            entry!(
                "plot_solve(eq, var[, range])   /   plot_roots   /   plot_solutions",
                "Solve an equation exactly, draw the curve and mark every solution. Optional range forms: `[-4, 4]`, `a, b`, or `var, a, b`.",
                "plot_solve(x^2 - 4 = 0, x, -4, 4);"
            ),
            entry!(
                "parametric_plot([f(t), g(t)], [t, a, b])",
                "Plot a parametric curve. Also accepts `f, g, [t, a, b]` or `f, g, t, a, b`.",
                "parametric_plot([cos(t), sin(t)], [t, 0, 2*%pi]);"
            ),
            entry!(
                "polar_plot(r(theta), [theta, a, b])",
                "Plot a polar curve r(theta). Also accepts `expr, theta, a, b`.",
                "polar_plot(1 + cos(theta), [theta, 0, 2*%pi]);"
            ),
        ],
    },
    HelpSection {
        title: "3D plotting",
        summary: "Interactive 3D surfaces and space curves with shaded triangle meshes and bounding-box axes.",
        entries: &[
            entry!(
                "plot3d(expr_or_list, [x, a, b], [y, c, d])",
                "Plot one or more surfaces z = f(x, y). Pass `[f, g, ...]` to overlay several surfaces with distinct colors. Ranges may also be written as `x, a, b`.",
                "plot3d([sin(x)*cos(y), exp(-(x^2+y^2)/4)], [x, -3, 3], [y, -3, 3]);"
            ),
            entry!(
                "implicit_plot3d(equation, [x, a, b], [y, c, d], [z, e, f])   /   plot_implicit3d   /   isosurface",
                "Extract and draw a 3D implicit isosurface in the given box using marching tetrahedra.",
                "implicit_plot3d(x^2 + y^2 + z^2 = 4, [x, -3, 3], [y, -3, 3], [z, -3, 3]);"
            ),
            entry!(
                "parametric_plot3d([f(t), g(t), h(t)], [t, a, b])",
                "Plot a 3D space curve. Also accepts `[f(t), g(t), h(t)], t, a, b`.",
                "parametric_plot3d([cos(t), sin(t), t/4], [t, 0, 8*%pi]);"
            ),
        ],
    },
];

fn matches(entry: &HelpEntry, section: &HelpSection, query: &str) -> bool {
    if query.is_empty() {
        return true;
    }
    let haystack = format!(
        "{} {} {} {} {}",
        section.title, section.summary, entry.signature, entry.description, entry.example
    )
    .to_lowercase();
    query
        .split_whitespace()
        .all(|term| haystack.contains(&term.to_lowercase()))
}

/// Draw the help view. Returns true when the user asks to go back to the notebook.
pub(crate) fn show(ui: &mut Ui, palette: &Palette, query: &mut String, body_size: f32) -> bool {
    let mut close = false;
    ui.horizontal(|ui| {
        ui.add_space(4.0);
        ui.vertical(|ui| {
            ui.label(
                RichText::new("Help & command reference")
                    .size(body_size * 1.35)
                    .strong()
                    .color(palette.text),
            );
            ui.label(
                RichText::new("Every MathCraft command, syntax form and plotting feature.")
                    .size(body_size * 0.9)
                    .color(palette.muted),
            );
        });
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            if Button::new("Back to notebook")
                .variant(Variant::SECONDARY)
                .show(ui)
                .clicked()
            {
                close = true;
            }
        });
    });
    ui.add_space(10.0);

    ui.horizontal(|ui| {
        ui.add_space(2.0);
        TextField::new("Search commands", Bind::bound(query))
            .lines(1)
            .sizing(Sizing::FillWidth)
            .placeholder("Filter commands, features or examples…")
            .id_salt("help-search")
            .show(ui);
    });
    if !query.is_empty() {
        ui.horizontal(|ui| {
            ui.add_space(2.0);
            if Button::new("Clear search")
                .variant(Variant::GHOST)
                .show(ui)
                .clicked()
            {
                query.clear();
            }
        });
    }
    ui.add_space(10.0);

    let mut total = 0usize;
    let mut visible_sections = 0usize;
    ScrollArea::vertical()
        .id_salt("help-sections")
        .auto_shrink([false, false])
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            for section in SECTIONS {
                let entries: Vec<&HelpEntry> = section
                    .entries
                    .iter()
                    .filter(|entry| matches(entry, section, query.trim()))
                    .collect();
                if entries.is_empty() {
                    continue;
                }
                visible_sections += 1;
                total += entries.len();
                Frame::new()
                    .fill(palette.raised)
                    .stroke(Stroke::new(1.0, palette.border))
                    .corner_radius(CornerRadius::same(10))
                    .inner_margin(Margin::same(14))
                    .show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        ui.label(
                            RichText::new(section.title)
                                .size(body_size * 1.08)
                                .strong()
                                .color(palette.accent),
                        );
                        ui.label(
                            RichText::new(section.summary)
                                .size(body_size * 0.85)
                                .color(palette.muted),
                        );
                        ui.add_space(8.0);
                        for (index, entry) in entries.iter().enumerate() {
                            if index > 0 {
                                ui.add_space(9.0);
                                ui.separator();
                                ui.add_space(9.0);
                            }
                            ui.label(
                                RichText::new(entry.signature)
                                    .monospace()
                                    .strong()
                                    .size(body_size * 0.92)
                                    .color(palette.text),
                            );
                            ui.add_space(2.0);
                            ui.label(
                                RichText::new(entry.description)
                                    .size(body_size * 0.88)
                                    .color(palette.muted),
                            );
                            ui.add_space(4.0);
                            Frame::new()
                                .fill(palette.sunken)
                                .corner_radius(CornerRadius::same(6))
                                .inner_margin(Margin::symmetric(8, 5))
                                .show(ui, |ui| {
                                    ui.set_width(ui.available_width());
                                    ui.label(
                                        RichText::new(entry.example)
                                            .monospace()
                                            .size(body_size * 0.84)
                                            .color(palette.text),
                                    );
                                });
                        }
                    });
                ui.add_space(10.0);
            }
            if visible_sections == 0 {
                Frame::new()
                    .fill(palette.panel)
                    .corner_radius(CornerRadius::same(8))
                    .inner_margin(Margin::same(14))
                    .show(ui, |ui| {
                        ui.label(
                            RichText::new("No matching commands. Try another search term.")
                                .color(palette.muted),
                        );
                    });
            } else {
                ui.label(
                    RichText::new(format!(
                        "{total} commands in {visible_sections} sections"
                    ))
                    .size(body_size * 0.8)
                    .color(palette.faint),
                );
                ui.add_space(6.0);
            }
        });
    close
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn help_lists_every_command_and_alias() {
        let all = SECTIONS
            .iter()
            .flat_map(|s| s.entries.iter())
            .map(|e| e.signature)
            .collect::<Vec<_>>()
            .join("\n");
        for needle in [
            "diff(", "integrate(", "solve(", "subst(", "expand(", "multthru", "distrib",
            "factor(", "simplify(", "ratsimp", "fullratsimp", "radcan", "together",
            "trigsimp", "trigexpand", "numerator", "denominator", "limit(", "taylor(",
            "coeff(", "degree(", "hipow", "sum(", "product(", "makelist", "length(",
            "first(", "last(", "rest(", "reverse(", "append(", "part(", "gcd(", "lcm(",
            "mod(", "float(", "numer(", "bfloat(", "matrix(", "determinant", "det(",
            "transpose", "inverse", "invert", "lhs(", "rhs(", "kill(", "reset(",
            "ev(", "at(", "plot2d", "plot3d", "implicit_plot", "plot_implicit",
            "contour_plot", "plot_solve", "plot_roots", "plot_solutions",
            "parametric_plot", "polar_plot", "implicit_plot3d", "plot_implicit3d",
            "isosurface", "parametric_plot3d", "sin(", "cos(", "tan(", "sinh(",
            "cosh(", "tanh(", "exp(", "log(", "sqrt(", "abs(", "floor(", "ceiling",
            "ceil(", "round(", "ode2(", "dsolve(", "odesolve(", "solve([",
            "nsolve(", "find_root(", "trace(", "rank(", "charpoly(",
            "eigenvalues(", "eigvals(", "laplace(", "ilaplace(", "ident(",
            "identity(", "appell_f1(", "Ci(", "Si(", "complex_parts(", "cauchy_riemann(",
            "contour_integral(", "winding_number(", "residue(", "laurent(", "singularity(",
            "cauchy_integral(", "allroots(", "roots(", "polar(", "rect(", "mobius(",
            "joukowsky(", "domain_coloring(", "analytic_landscape(", "conformal_map(",
            "mandelbrot_plot", "julia_plot", "uniform_flow(", "flow_around_circle(", "complex(", "cis(",
            "riemann_sphere(", "complex_power(", "continuous(", "joukowsky_airfoil(",
        ] {
            assert!(all.contains(needle), "help is missing {needle}");
        }
    }
}
