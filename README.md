# MathCraft

A standalone, local-first symbolic notebook written in Rust. It combines:

- **`crates/cas`** — a dependency-free Rust computer-algebra engine. It parses Maxima-style
  syntax and supports exact rational arithmetic, symbolic simplification, expansion, factoring,
  differentiation, integration (including polynomial integration by parts, Appell F1 forms
  for powers of `a + b*cosh(x)`, `Ci`/`Si` for `cos(e^x)`/`sin(e^x)`, and a complex-analysis
  suite: exact Gaussian arithmetic, `re`/`im`/`conj`/`abs`/`arg`/`polar`/`roots`/`allroots`,
  Cauchy-Riemann checks, contour integration, residues, Laurent series, singularity
  classification, Möbius/Joukowsky maps, domain coloring, fractals and conformal plots), finite limits and
  Taylor polynomials, solving single equations and systems (including nonlinear two-variable
  systems via resultants), numeric root finding (`nsolve`, `find_root`), first-order
  linear/separable ODEs and second-order constant-coefficient ODEs (`ode2`), matrices
  (including `A . B` multiplication, `invert`, `trace`, `rank`, `charpoly`, `eigenvalues`),
  Laplace and inverse Laplace transforms (`laplace`, `ilaplace`), lists, finite sums/products, `makelist`,
  user-defined functions (`f(x) := ...`), assignments and substitutions, plus plain-text and
  LaTeX output.
- **`crates/app`** — the desktop notebook UI, called **MathCraft**, built with
  [storytold's craft-libs](https://github.com/storytold/craft-libs) (`craft` facade, `craft-ui`
  widgets and app shell, `craft-theme` themes, `craft-settings` preferences, and `craft-math`
  for the OMML math tree).  Formulas are typeset natively with a KaTeX-inspired layout engine
  (fractions, radicals, scripts, stretched delimiters, matrices, accents and operators), without
  a browser or JavaScript runtime.
- **Notebooks** — create, rename, delete, import/export `.mthc` JSON files, and auto-save a local
  notebook library. Markdown cells support headings, lists, code, emphasis, inline `$...$`
  formulas and `$$...$$` display formulas. Input cells evaluate with **Ctrl+Enter** or **Run**.
- **Help & export** — an embedded **Help & commands** reference lists every supported command
  with examples and is searchable. Notebooks export to PDF (typeset formulas and vector plots),
  export as Markdown, or copy as a standalone LaTeX document.

## Build and run

Prerequisites: Rust 1.95+ (the project uses edition 2024), a working desktop/GPU environment,
and `pkg-config`-free pure-Rust crates from crates.io plus the pinned storytold craft-libs/egui
forks (fetched by Cargo).

```sh
cd interfaces/mathcraft
cargo build -p mathcraft
cargo run -p mathcraft        # desktop app
```

The command-line engine is also self-contained and useful natively:

```sh
cargo run -p mathcraft-cas -- 'diff(sin(x)*x, x);'
printf 'factor(x^2-1);\n' | cargo run -p mathcraft-cas
```

## WebAssembly and Linux packages

The browser build lives in `crates/web` and uses the exact same `MathCraftApp` UI library as the
desktop binary (`mathcraft_app::app::MathCraftApp`); only persistence and file dialogs use browser
equivalents (`localStorage`, browser picker/download). It is built with [Trunk](https://trunkrs.dev/):

```sh
rustup target add wasm32-unknown-unknown
cargo install trunk --locked
cargo install wasm-bindgen-cli --version 0.2.130 --locked
bash packaging/web/package.sh        # dist/release/mathcraft-web-<version>.zip
```

The resulting zip is a self-contained static site (WebGPU with WebGL2 fallback); notebooks and
preferences are stored in `localStorage`, and import/export use the browser file picker and
downloads.

Linux packages are built with:

```sh
bash packaging/linux/package.sh      # .deb, .rpm, .AppImage and .tar.gz in dist/release/
```

The script stages a FHS tree under `packaging/linux` and uses `nfpm` for deb/rpm and pinned
`appimagetool`/type2-runtime downloads for the AppImage. Packages contain `mathcraft` and the
`mathcraft-cas` command-line engine, a desktop entry, AppStream metadata and hicolor icons.

Windows packages are built with:

```powershell
pwsh -File scripts/package-windows.ps1   # NSIS installer .exe + portable .zip in dist/release/
```

The installer is per-user, creates Start Menu/Desktop shortcuts, registers `.mthc` notebooks and
includes an uninstaller; the portable zip holds `mathcraft.exe`, `mathcraft-cas.exe`, README and
license.

GitHub Actions workflows live in `.github/workflows/`:

- `ci.yml` — runs the Maxima compatibility e2e suite and app tests, builds the WebAssembly zip,
  and builds Linux packages on every push/PR.
- `release.yml` — builds the WebAssembly, Linux and Windows artifacts on `v*` tags and attaches
  them to the GitHub release with a combined `SHA256SUMS.txt`.

## Plotting

Plot commands return interactive notebook outputs; multiple functions/surfaces can be plotted together:

```maxima
plot2d([sin(x), cos(x), x/4], [x, -6, 6]);                                /* explicit functions */
parametric_plot([cos(t), sin(t)], [t, 0, 2*%pi]);                         /* parametric curve */
polar_plot(1 + cos(theta), [theta, 0, 2*%pi]);                             /* polar curve */
implicit_plot(x^2 + y^2 = 4, [x, -3, 3], [y, -3, 3]);                      /* implicit equation */
contour_plot(x^2 - y^2, [x, -3, 3], [y, -3, 3], 7);                        /* contour levels */
plot_solve(x^2 - 4 = 0, x, -4, 4);                                         /* curve + solution markers */
plot3d([sin(x)*cos(y), exp(-(x^2+y^2)/4)], [x, -3, 3], [y, -3, 3]);        /* multiple surfaces */
implicit_plot3d(x^2 + y^2 + z^2 = 4, [x, -3, 3], [y, -3, 3], [z, -3, 3]);  /* 3D implicit surface */
parametric_plot3d([cos(t), sin(t), t/4], [t, 0, 8*%pi]);                   /* space curve */
```

2D plots support drag-to-pan, Shift+wheel zoom, hover coordinates, legends, Reset, Box zoom and
Uniform-axis buttons, plus double-click reset. 3D plots support drag-to-rotate, Shift+wheel zoom,
Reset, shaded triangle meshes, bounding boxes/axes and double-click reset. Multiple plot commands
in one cell overlay automatically when they share a dimension (2D or 3D), each with a distinct
color and a typeset legend entry; mixed 2D/3D plots remain separate. Result blocks support Copy
code / Copy LaTeX and right-click Plot 2D/3D. Plot data is saved in notebook outputs and embedded
in PDF and LaTeX exports.

## Complex analysis

The CAS includes the computational toolkit of the complex-analysis text:

- **Complex arithmetic & functions**: exact Gaussian rationals, `%i`, principal `log`/`sqrt`/powers,
  `re`/`im`/`conj`/`abs`/`arg`, `polar`/`rect`/`complex`/`cis`, `roots`/`nthroots`, and
  `allroots`/`complex_roots` (Durand-Kerner).
- **Plane geometry & calculus**: `riemann_sphere` and inverse, `complex_parts`,
  `cauchy_riemann`, `analytic`/`holomorphic`, `complex_diff`, complex `limit`/`taylor`, and
  `continuous`.
- **Integration & singularities**: `contour_integral` with `circle`, `segment` and `polygon`
  paths, `winding_number`, `residue`, `laurent`/`laurent_series`, `singularity` classes,
  and `cauchy_integral`.
- **Mappings & potentials**: `mobius`/`linear_fractional` and inverse, `joukowsky` and inverse,
  `joukowsky_airfoil`, `uniform_flow`, `flow_around_circle` and `complex_potential`.
- **Complex plots**: `domain_coloring`/`complex_plot` (phase hue + log-modulus shading with
  branch cuts), `analytic_landscape` (`|f(z)|` surface), `mandelbrot_plot`, `julia_plot` and
  `conformal_map` grid images.

```maxima
domain_coloring(z^2, [x, -2, 2], [y, -2, 2]);
conformal_map(z^2, [x, -1, 1], [y, -1, 1]);
residue(1/(z^2+1), z, %i);              /* -%i/2 */
contour_integral(1/z, z, circle(0,1));  /* 2*pi*%i numerically */
```

## Help, export and clipboard

- **Help & commands** in the sidebar (or **Help** in the toolbar) opens the searchable in-app
  command reference covering syntax, algebra, calculus, lists, matrices, and 2D/3D plotting.
- **Export PDF** writes a paginated PDF with selectable text, typeset equations and vector plots.
- **Export Markdown** writes Markdown with fenced inputs, LaTeX display math and plot summaries.
- **Copy LaTeX** copies a standalone LaTeX article including equations and TikZ/PGFPlots figures.

## Tests

```sh
cargo test -p mathcraft-cas                     # unit tests
cargo test -p mathcraft-cas --test e2e_maxima   # compatibility against installed maxima
```

`e2e_maxima.rs` runs 136 cases through both MathCraft and
`maxima --very-quiet --no-init`, then asks Maxima itself whether the two results are equivalent
(`is(equal(...))`, with a `ratsimp(trigsimp(mc - mx)) = 0` fallback for scalar expressions).
List results of equations are compared as sets because Maxima's root order can vary. If
`maxima` is not on `PATH`, the test prints `SKIPPED` and passes.

## Icon, launcher and Linux AppImage

MathCraft ships an SVG/PNG application icon (`assets/app-icon/`), a `mathcraft` desktop
launcher (`packaging/linux/io.github.tizbac.mathcraft.desktop`) and AppStream metadata.
`packaging/linux/package.sh` builds an AppImage (plus `.deb`, `.rpm` and `.tar.gz`) with the
launcher, icon and embedded `mathcraft-cas` CLI:

```sh
bash packaging/linux/package.sh                    # all formats
bash packaging/linux/package.sh --formats appimage # AppImage only
```

## Scope

MathCraft deliberately implements a broad, tested subset of Maxima's language and algebra in
one self-contained Rust crate; it is not a line-for-line port of the entire decades-old Maxima
codebase. Unsupported commands return an explicit error instead of guessing. The compatibility
suite documents the behaviors currently checked against Maxima 5.x.

## Layout

```
interfaces/mathcraft/
  Cargo.toml            workspace (cas + desktop app)
  crates/cas/           dependency-free symbolic algebra core
    src/ast.rs          expression tree and rational helpers
    src/parser.rs       Maxima-like reader
    src/simplify.rs     canonical simplification, expansion, numeric evaluation
    src/calculus.rs     differentiation, integration, solving, factoring
    src/algebra.rs      rational combination, trig rewriting, limits, Taylor series
    src/format.rs       plain-text and LaTeX writers
    src/numeric.rs      numerical root finding (nsolve, find_root)
    src/ode.rs          differential equation solver (ode2)
    src/plot.rs         plot sampling, contours, 3D meshes and implicit isosurfaces
    src/polysys.rs      resultant-based nonlinear polynomial system solver
    src/session.rs      evaluation session, variables, functions, matrix/list commands
    src/transforms.rs   Laplace and inverse Laplace transforms
    tests/e2e_maxima.rs end-to-end comparison against the maxima binary
  crates/app/           desktop notebook UI and math typesetter (shared library + native binary)
    src/lib.rs          shared app modules
    src/main.rs         native binary entry point
    src/app.rs          craft-ui shell, sidebar, notebook workspace, toolbar (native + wasm)
    src/help.rs         embedded searchable command reference
    src/latex_export.rs standalone LaTeX export
    src/markdown_export.rs Markdown export
    src/math_render.rs  native KaTeX-like formula layout and Markdown renderer
    src/notebook.rs     notebook model, local/fs and localStorage libraries, import/export
    src/pdf_export.rs   vector PDF export with math typesetting and plots
    src/plot.rs         interactive egui 2D/3D plot renderers
    src/prefs.rs        craft-settings preferences
  crates/web/           browser shell for Trunk/WebAssembly
  assets/app-icon/      app icon (SVG and generated PNG sizes)
  assets/fonts/         embedded DejaVu fonts for PDF export and its license
  packaging/            Linux packages and web bundle scripts
  .github/workflows/    CI and release actions
```
