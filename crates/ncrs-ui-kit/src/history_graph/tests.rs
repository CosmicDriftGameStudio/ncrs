use super::below::{box_color, exact_level};
use super::*;

fn column(mean: f32, peak: f32) -> Option<Column> {
    Some(Column { mean, peak })
}

fn plot() -> Plot {
    Plot {
        left: SCALE_GUTTER,
        right: SCALE_GUTTER + 40.0,
        top: 0.0,
        height: 40.0,
        upward: true,
    }
}

#[test]
fn a_height_comes_in_whole_steps() {
    assert_eq!(level(50.0, 100.0, 40.0), 20.0);
    assert_eq!(level(56.0, 100.0, 40.0), 24.0);
    assert_eq!(level(200.0, 100.0, 40.0), 40.0);
}

#[test]
fn a_tiny_value_shows_one_step_and_nothing_shows_none() {
    assert_eq!(level(0.3, 100.0, 40.0), 4.0);
    assert_eq!(level(0.1, 100.0, 40.0), 0.0);
    assert_eq!(level(0.0, 100.0, 40.0), 0.0);
    assert_eq!(level(5.0, 0.0, 40.0), 0.0);
}

#[test]
fn a_click_is_a_share_of_the_plot_right_of_the_scale() {
    assert_eq!(fraction_at(10.0, 240.0, SCALE_GUTTER), 0.0);
    assert_eq!(fraction_at(148.0, 240.0, SCALE_GUTTER), 0.5);
    assert_eq!(fraction_at(900.0, 240.0, SCALE_GUTTER), 1.0);
    assert_eq!(fraction_at(10.0, 30.0, SCALE_GUTTER), 0.0);
}

#[test]
fn the_columns_of_a_width_leave_the_scale_free() {
    assert_eq!(columns_in(SCALE_GUTTER + 42.0), 10);
    assert_eq!(columns_in(SCALE_GUTTER), 0);
    assert_eq!(columns_in(0.0), 0);
}

#[test]
fn columns_stand_flush_right_and_those_left_of_the_scale_are_dropped() {
    let columns = vec![column(100.0, 100.0); 12];
    let batches = column_rects(&columns, &[], 100.0, plot());
    assert_eq!(batches.calm.len(), 10);
    assert_eq!(batches.calm.last().map(|rect| rect.x), Some(92.0));
}

#[test]
fn a_column_is_as_high_as_its_peak_and_busy_is_apart() {
    let columns = [column(50.0, 100.0), column(50.0, 50.0)];
    let batches = column_rects(&columns, &[true, false], 100.0, plot());
    let heights = |rects: &[Rectangle]| -> Vec<f32> { rects.iter().map(|r| r.height).collect() };
    assert_eq!(heights(&batches.busy), [40.0]);
    assert_eq!(heights(&batches.calm), [20.0]);
}

#[test]
fn no_input_and_only_gaps_draw_no_column() {
    for columns in [Vec::new(), vec![None; 5]] {
        let batches = column_rects(&columns, &[], 100.0, plot());
        assert!(batches.calm.is_empty() && batches.busy.is_empty());
    }
}

#[test]
fn mirrored_plots_share_the_height_by_their_maxima() {
    assert_eq!(split_mirrored(101.0, 75.0, 25.0), (72.0, 28.0));
    assert_eq!(split_mirrored(101.0, 100.0, 0.0), (88.0, 12.0));
    assert_eq!(split_mirrored(101.0, 0.0, 100.0), (4.0, 96.0));
}

#[test]
fn a_grid_line_never_lies_in_a_step_gap() {
    for height in [40.0, 41.0, 42.0, 43.0] {
        let y = clear_of_stripes(height / 2.0, 0.0, height);
        assert!((y - first_stripe(height)).rem_euclid(LEVEL_STEP) >= 0.5);
    }
}

#[test]
fn what_hangs_below_tells_values_apart_that_share_a_box() {
    let height = crate::theme::size::GRAPH_BELOW;
    assert_eq!(level(58.0, 72.0, height), level(60.0, 72.0, height));
    assert!(exact_level(58.0, 72.0, height) < exact_level(60.0, 72.0, height));
    assert_eq!(exact_level(72.0, 72.0, height), height);
    assert_eq!(exact_level(0.1, 72.0, height), 1.0);
    assert_eq!(exact_level(0.0, 72.0, height), 0.0);
}

#[test]
fn the_color_below_follows_the_value_and_not_the_scale() {
    let palette = Palette::default();
    let heat = Heat {
        offset: 12.0,
        from: 24.0,
        to: 96.0,
    };
    assert_eq!(heat.color(12.0, &palette), git::orange());
    assert_eq!(heat.color(84.0, &palette), palette.error);
    assert_eq!(heat.color(200.0, &palette), palette.error);
    let between = heat.color(48.0, &palette);
    assert!(between != git::orange() && between != palette.error);

    let scaled = |max| Below {
        series: Series {
            max,
            ..Series::default()
        },
        heat: Some(heat),
        ..Below::default()
    };
    let height = crate::theme::size::GRAPH_BELOW;
    assert_eq!(
        box_color(&scaled(72.0), 5.0, height, &palette),
        box_color(&scaled(144.0), 2.0, height, &palette)
    );
}

#[test]
fn a_press_on_the_scale_picks_no_moment() {
    let overlay = OverlayProgram {
        gutter: SCALE_GUTTER,
        has_names: false,
        has_below: false,
        background: Color::BLACK,
        ticks: Vec::new(),
        cursor: None,
        walk: None,
        on_pick: Some(Box::new(|share| share)),
        on_hover: None,
        palette: crate::palette::ThemePreset::DEFAULT.palette(),
    };
    let bounds = Rectangle::new(Point::ORIGIN, Size::new(240.0, 40.0));
    let pressed_at = |x: f32| {
        canvas::Program::update(
            &overlay,
            &mut OverlayState::default(),
            &canvas::Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left)),
            bounds,
            mouse::Cursor::Available(Point::new(x, 20.0)),
        )
    };
    assert!(pressed_at(SCALE_GUTTER - 2.0).is_none());
    assert!(pressed_at(SCALE_GUTTER + 2.0).is_some());
}
