use mathcraft_cas::plot::PlotSpec;
use mathcraft_cas::Engine;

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
fn plot2d_multiple_functions() {
    let mut e = Engine::new();
    let PlotSpec::Plot2D(data) = plot(&mut e, "plot2d([sin(x), cos(x), x/3], [x, -6, 6]);") else {
        panic!("expected 2d plot");
    };
    assert_eq!(data.curves.len(), 3);
    assert!(data.curves.iter().all(|c| !c.segments.is_empty()));
    assert!(data.x_min < data.x_max && data.y_min < data.y_max);
}

#[test]
fn implicit_contour_and_solution_plots() {
    let mut e = Engine::new();
    let PlotSpec::Plot2D(circle) =
        plot(&mut e, "implicit_plot(x^2 + y^2 = 4, [x, -3, 3], [y, -3, 3]);")
    else {
        panic!("expected 2d plot");
    };
    assert!(!circle.contours.is_empty());
    assert!(circle.contours.iter().all(|s| s.level == 0.0));

    let PlotSpec::Plot2D(contours) =
        plot(&mut e, "contour_plot(x^2 - y^2, [x, -3, 3], [y, -3, 3], 5);")
    else {
        panic!("expected 2d plot");
    };
    assert!(!contours.contours.is_empty());

    let PlotSpec::Plot2D(roots) = plot(&mut e, "plot_solve(x^2 - 4 = 0, x, -4, 4);") else {
        panic!("expected 2d plot");
    };
    assert!(!roots.curves.is_empty());
    assert_eq!(roots.points.len(), 2);
    let xs: Vec<f64> = roots.points.iter().map(|p| p.x).collect();
    assert!((xs[0] + 2.0).abs() < 1e-6 && (xs[1] - 2.0).abs() < 1e-6);
}

#[test]
fn parametric_polar_and_3d_plots() {
    let mut e = Engine::new();
    let PlotSpec::Plot2D(param) =
        plot(&mut e, "parametric_plot([cos(t), sin(t)], [t, 0, 2*%pi]);")
    else {
        panic!("expected 2d plot");
    };
    assert!(!param.curves.is_empty());
    let PlotSpec::Plot2D(polar) = plot(&mut e, "polar_plot(1 + cos(theta), [theta, 0, 2*%pi]);")
    else {
        panic!("expected 2d plot");
    };
    assert!(!polar.curves.is_empty());

    let PlotSpec::Plot3D(surfaces) =
        plot(&mut e, "plot3d([sin(x)*cos(y), exp(-(x^2+y^2)/4)], [x, -3, 3], [y, -3, 3]);")
    else {
        panic!("expected 3d plot");
    };
    assert_eq!(surfaces.meshes.len(), 2);
    assert!(surfaces.meshes.iter().all(|m| !m.triangles.is_empty()));

    let PlotSpec::Plot3D(sphere) =
        plot(&mut e, "implicit_plot3d(x^2 + y^2 + z^2 = 4, [x, -3, 3], [y, -3, 3], [z, -3, 3]);")
    else {
        panic!("expected 3d plot");
    };
    assert!(!sphere.meshes.is_empty());
    assert!(!sphere.meshes[0].triangles.is_empty());
    assert!(sphere.meshes[0].vertices.iter().all(|v| v.iter().all(|c| c.is_finite())));
}

#[test]
fn sqrt_branches_reach_domain_boundaries() {
    let mut e = Engine::new();
    let PlotSpec::Plot2D(data) =
        plot(&mut e, "plot2d([-sqrt(-x^2 + 0.5), sqrt(-x^2 + 0.5)], [x, -6, 6]);")
    else {
        panic!("expected 2d plot");
    };
    let bound = 0.5_f64.sqrt();
    for curve in &data.curves {
        let mut xs = Vec::new();
        for segment in &curve.segments {
            for point in segment {
                xs.push(point[0]);
            }
        }
        let min = xs.iter().cloned().fold(f64::INFINITY, f64::min);
        let max = xs.iter().cloned().fold(f64::NEG_INFINITY, f64::max);
        assert!((min + bound).abs() < 1e-5, "min {min} != -{bound}");
        assert!((max - bound).abs() < 1e-5, "max {max} != {bound}");
    }
}

#[test]
fn plot3d_sqrt_sheets_meet_at_domain_boundaries() {
    let mut e = Engine::new();
    let PlotSpec::Plot3D(data) =
        plot(
            &mut e,
            "plot3d([-sqrt(-x^2 + 0.5), sqrt(-x^2 + 0.5)], [x, -6, 6], [y, -6, 6]);",
        )
    else {
        panic!("expected 3d plot");
    };
    assert_eq!(data.meshes.len(), 2);
    let bound = 0.5_f64.sqrt();
    for mesh in &data.meshes {
        assert!(!mesh.triangles.is_empty());
        let xs: Vec<f64> = mesh.vertices.iter().map(|v| v[0]).collect();
        let min_x = xs.iter().cloned().fold(f64::INFINITY, f64::min);
        let max_x = xs.iter().cloned().fold(f64::NEG_INFINITY, f64::max);
        assert!((min_x + bound).abs() < 1e-5, "min_x={min_x}");
        assert!((max_x - bound).abs() < 1e-5, "max_x={max_x}");
        let edge_z = mesh
            .vertices
            .iter()
            .filter(|v| (v[0].abs() - bound).abs() < 1e-4)
            .map(|v| v[2].abs())
            .fold(f64::INFINITY, f64::min);
        assert!(edge_z < 1e-4, "sheet does not reach z=0 at boundary: {edge_z}");
    }
}

#[test]
fn same_dimension_plots_in_one_cell_overlay() {
    let mut e = Engine::new();
    let response = e.evaluate(
        "plot2d(sin(x), [x, -6, 6]);\nplot2d(cos(x), [x, -6, 6]);",
    );
    assert!(response.error.is_none(), "{:?}", response.error);
    assert_eq!(response.outputs.len(), 1);
    let output = &response.outputs[0];
    assert_eq!(output.kind, "plot2d");
    let Some(PlotSpec::Plot2D(data)) = &output.plot else {
        panic!("expected merged 2d plot");
    };
    assert_eq!(data.curves.len(), 2);
    assert_ne!(data.curves[0].label, data.curves[1].label);
    assert!(data.title.contains("sin(x)") && data.title.contains("cos(x)"));

    let response = e.evaluate(
        "plot3d(sin(x)*cos(y), [x, -2, 2], [y, -2, 2]);\n\
         plot3d(cos(x)*sin(y), [x, -2, 2], [y, -2, 2]);",
    );
    assert!(response.error.is_none(), "{:?}", response.error);
    assert_eq!(response.outputs.len(), 1);
    let Some(PlotSpec::Plot3D(data)) = &response.outputs[0].plot else {
        panic!("expected merged 3d plot");
    };
    assert_eq!(data.meshes.len(), 2);
    assert_ne!(data.meshes[0].label, data.meshes[1].label);
}

#[test]
fn different_plot_dimensions_stay_separate_and_merge_bounds() {
    let mut e = Engine::new();
    let response = e.evaluate(
        "plot2d(sin(x), [x, -1, 1]);\n\
         plot3d(x+y, [x, -1, 1], [y, -1, 1]);\n\
         plot2d(cos(x), [x, -2, 2]);",
    );
    assert!(response.error.is_none(), "{:?}", response.error);
    assert_eq!(response.outputs.len(), 2);
    let Some(PlotSpec::Plot2D(data)) = &response.outputs[0].plot else {
        panic!("expected merged 2d plot");
    };
    assert_eq!(data.curves.len(), 2);
    assert_eq!((data.x_min, data.x_max), (-2.0, 2.0));
    assert!(matches!(response.outputs[1].plot, Some(PlotSpec::Plot3D(_))));

    let response = e.evaluate(
        "implicit_plot(x^2+y^2=1, [x, -2, 2], [y, -2, 2]);\n\
         implicit_plot(x^2+y^2=2, [x, -2, 2], [y, -2, 2]);",
    );
    assert!(response.error.is_none(), "{:?}", response.error);
    assert_eq!(response.outputs.len(), 1);
    let Some(PlotSpec::Plot2D(data)) = &response.outputs[0].plot else {
        panic!("expected merged implicit contour plot");
    };
    assert!(data.contours.iter().any(|c| c.series == 0));
    assert!(data.contours.iter().any(|c| c.series == 1));

    let first = e.evaluate("plot2d(sin(x), [x, -1, 1]);");
    let second = e.evaluate("plot2d(cos(x), [x, -1, 1]);");
    assert_eq!(first.outputs.len(), 1);
    assert_eq!(second.outputs.len(), 1);
}
