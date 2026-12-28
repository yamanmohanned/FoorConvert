use geometry_engine::*;
use proptest::prelude::*;

fn pt() -> impl Strategy<Value = Point> {
    (-1e4..1e4f64, -1e4..1e4f64).prop_map(|(x, y)| Point::new(x, y))
}

proptest! {
    #[test]
    fn homography_round_trips(angle in -3.0..3.0f64, dx in -1e3..1e3f64, dy in -1e3..1e3f64, s in 0.1..10.0f64, p in pt()) {
        let h = Homography::rotation(angle).then(&Homography::scale(s, s)).then(&Homography::translation(dx, dy));
        let q = h.inverse().unwrap().apply(h.apply(p));
        prop_assert!(q.distance(p) < 1e-6);
    }

    #[test]
    fn quad_homography_maps_corners(ox in -20.0..20.0f64, oy in -20.0..20.0f64) {
        let src = [Point::new(0.0, 0.0), Point::new(400.0, 0.0), Point::new(400.0, 300.0), Point::new(0.0, 300.0)];
        let dst = [Point::new(ox, oy), Point::new(420.0, oy / 2.0), Point::new(390.0, 310.0), Point::new(10.0, 300.0 + ox)];
        let h = Homography::from_quad(src, dst).unwrap();
        for i in 0..4 {
            prop_assert!(h.apply(src[i]).distance(dst[i]) < 1e-6);
        }
    }

    #[test]
    fn segment_intersection_lies_on_both(a in pt(), b in pt(), c in pt(), d in pt()) {
        let s = Segment::new(a, b);
        let t = Segment::new(c, d);
        if let Some(p) = s.intersection(&t) {
            prop_assert!(s.distance_to(p) < 1e-5);
            prop_assert!(t.distance_to(p) < 1e-5);
        }
    }

    #[test]
    fn circle_fit_recovers_parameters(cx in -500.0..500.0f64, cy in -500.0..500.0f64, r in 10.0..500.0f64, start in 0.0..6.0f64, sweep in 0.8..5.0f64) {
        let arc = Arc::new(Point::new(cx, cy), r, start, sweep);
        let pts: Vec<Point> = (0..40).map(|i| arc.point_at(i as f64 / 39.0)).collect();
        let f = fit_circle(&pts).unwrap();
        prop_assert!(f.center.distance(arc.center) < 1e-4, "center {:?}", f);
        prop_assert!((f.radius - r).abs() < 1e-4);
    }

    #[test]
    fn three_point_arc_passes_through_points(cx in -500.0..500.0f64, r in 10.0..500.0f64, start in 0.0..6.0f64, sweep in 0.5..6.0f64) {
        let arc = Arc::new(Point::new(cx, 0.0), r, start, sweep);
        let got = Arc::from_three_points(arc.start_point(), arc.mid_point(), arc.end_point()).unwrap();
        prop_assert!(got.center.distance(arc.center) < 1e-5);
        prop_assert!(got.distance_to(arc.point_at(0.25)) < 1e-5);
        prop_assert!((got.sweep - sweep).abs() < 1e-6);
    }

    #[test]
    fn rdp_error_is_bounded(ys in prop::collection::vec(-5.0..5.0f64, 3..80), eps in 0.1..4.0f64) {
        let pts: Vec<Point> = ys.iter().enumerate().map(|(i, &y)| Point::new(i as f64, y)).collect();
        let kept = simplify_rdp(&pts, eps);
        for w in kept.windows(2) {
            let chord = Segment::new(pts[w[0]], pts[w[1]]);
            for p in &pts[w[0]..=w[1]] {
                prop_assert!(chord.distance_to(*p) <= eps + 1e-9);
            }
        }
    }

    #[test]
    fn ring_area_is_translation_invariant(dx in -1e5..1e5f64, dy in -1e5..1e5f64) {
        let ring = [Point::new(0.0, 0.0), Point::new(7.0, 0.0), Point::new(7.0, 3.0), Point::new(0.0, 3.0)];
        let moved: Vec<Point> = ring.iter().map(|&p| p + Point::new(dx, dy)).collect();
        prop_assert!((ring_area(&moved) - 21.0).abs() < 1e-6);
        prop_assert!(ring_is_simple(&moved));
    }
}

#[test]
fn bowtie_is_not_simple() {
    let ring = [Point::new(0.0, 0.0), Point::new(10.0, 10.0), Point::new(10.0, 0.0), Point::new(0.0, 10.0)];
    assert!(!ring_is_simple(&ring));
}
