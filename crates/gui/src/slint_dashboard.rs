use std::cell::RefCell;
use std::error::Error;
use std::rc::Rc;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use slint::fontique_012::{fontique, shared_collection};
use slint::winit_030::{EventResult, WinitWindowAccessor, winit::event::WindowEvent};
use slint::{ComponentHandle, ModelRc, VecModel};

use crate::desktop::{MonitorWake, ScaleApp};
use crate::scale_setup::SetupDialog;
use crate::tray;
use crate::weight_plot::{self, Chart, Tick};
use crate::weight_series::GroupBy;

slint::slint! {
    #[edition = "1.19"]
    import { ChartAction, ChartLabel, ChartPoint, Dashboard, ScaleItem } from "dashboard.slint";
    export { ChartAction, ChartLabel, ChartPoint, Dashboard, ScaleItem }
}

pub(super) fn run() -> Result<(), Box<dyn Error>> {
    slint::BackendSelector::new()
        .backend_name("winit-skia-software".into())
        .select()?;
    shared_collection().register_fonts(
        fontique::Blob::new(Arc::new(epaint_default_fonts::UBUNTU_LIGHT)),
        None,
    );

    let dashboard = Dashboard::new()?;
    let app = Rc::new(RefCell::new(ScaleApp::start(DashboardWake {
        dashboard: dashboard.as_weak(),
        pending: Arc::default(),
    })));
    let chart = Rc::new(RefCell::new(Chart::new(Vec::new())));
    bind_monitor(&dashboard, &app, &chart);
    bind_setup(&dashboard, &app);
    bind_chart(&dashboard, &chart);
    bind_tray(&dashboard);
    dashboard.invoke_refresh();
    dashboard.run()?;
    Ok(())
}

struct DashboardWake {
    dashboard: slint::Weak<Dashboard>,
    pending: Arc<AtomicBool>,
}

impl MonitorWake for DashboardWake {
    fn wake(&self) {
        if self.pending.swap(true, Ordering::AcqRel) {
            return;
        }
        let pending = Arc::clone(&self.pending);
        if self
            .dashboard
            .upgrade_in_event_loop(move |dashboard| {
                pending.store(false, Ordering::Release);
                dashboard.invoke_refresh();
            })
            .is_err()
        {
            self.pending.store(false, Ordering::Release);
        }
    }
}

fn bind_monitor(dashboard: &Dashboard, app: &Rc<RefCell<ScaleApp>>, chart: &Rc<RefCell<Chart>>) {
    let weak = dashboard.as_weak();
    let app = Rc::clone(app);
    let chart = Rc::clone(chart);
    dashboard.on_refresh(move || {
        let Some(dashboard) = weak.upgrade() else {
            return;
        };
        let mut app = app.borrow_mut();
        if app.receive_events() {
            chart.borrow_mut().replace_history(&app.history);
            render_chart(&dashboard, &chart);
        }

        let (status, failed) = app.status();
        dashboard.set_monitor_status(status.into());
        dashboard.set_monitor_failed(failed);
        dashboard.set_weight_hints(model(
            app.weight_hints
                .iter()
                .map(|hint| hint.as_str().into())
                .collect(),
        ));
        dashboard.set_history_error(app.history_error.as_deref().unwrap_or_default().into());
        dashboard.set_scales(model(
            app.scales()
                .map(|row| ScaleItem {
                    name: row.scale.name().to_string().into(),
                    address: row.scale.address().to_string().into(),
                    weight: row.weight_label().unwrap_or_default().into(),
                    signal: row.scale.signal_strength().to_string().into(),
                    connection: row.connection_label().into(),
                })
                .collect(),
        ));

        present_setup(&dashboard, app.setup_dialog.as_ref());
    });
}

fn bind_setup(dashboard: &Dashboard, app: &Rc<RefCell<ScaleApp>>) {
    let weak = dashboard.as_weak();
    let setup_app = Rc::clone(app);
    dashboard.on_begin_setup(move || {
        let Some(dashboard) = weak.upgrade() else {
            return;
        };
        let mut app = setup_app.borrow_mut();
        app.start_setup();
        dashboard.set_setup_action_message("".into());
        present_setup(&dashboard, app.setup_dialog.as_ref());
    });

    let weak = dashboard.as_weak();
    let setup_app = Rc::clone(app);
    dashboard.on_cancel_setup(move || {
        let Some(dashboard) = weak.upgrade() else {
            return;
        };
        let app = setup_app.borrow();
        if let Some(dialog) = &app.setup_dialog {
            dialog.cancel();
        }
        present_setup(&dashboard, app.setup_dialog.as_ref());
    });

    let weak = dashboard.as_weak();
    let setup_app = Rc::clone(app);
    dashboard.on_close_setup(move || {
        let Some(dashboard) = weak.upgrade() else {
            return;
        };
        let mut app = setup_app.borrow_mut();
        if matches!(app.setup_dialog, Some(SetupDialog::Finished(_))) {
            app.setup_dialog = None;
            present_setup(&dashboard, None);
        }
    });

    let weak = dashboard.as_weak();
    let setup_app = Rc::clone(app);
    dashboard.on_use_sign_in_link(move |copy| {
        let Some(dashboard) = weak.upgrade() else { return };
        let app = setup_app.borrow();
        let Some(link) = app.setup_dialog.as_ref().and_then(|dialog| dialog.view().link) else {
            return;
        };
        let message = if copy {
            match arboard::Clipboard::new().and_then(|mut clipboard| clipboard.set_text(link)) {
                Ok(()) => "Sign-in link copied.".into(),
                Err(error) => format!("Could not copy the sign-in link. {error}"),
            }
        } else {
            match webbrowser::open(link) {
                Ok(()) => String::new(),
                Err(error) => format!("Could not open your browser. Copy the sign-in link to open it manually. {error}"),
            }
        };
        dashboard.set_setup_action_message(message.into());
    });
}

fn present_setup(dashboard: &Dashboard, dialog: Option<&SetupDialog>) {
    if let Some(dialog) = dialog {
        let view = dialog.view();
        dashboard.set_setup_message(view.message.into());
        dashboard.set_setup_detail(view.detail.into());
        dashboard.set_setup_failed(view.failed);
        dashboard.set_setup_finished(view.finished);
        dashboard.set_setup_can_cancel(view.can_cancel);
        dashboard.set_setup_has_link(view.link.is_some());
        if view.link.is_none() {
            dashboard.set_setup_action_message("".into());
        }
    }
    dashboard.set_setup_open(dialog.is_some());
}

fn bind_tray(dashboard: &Dashboard) {
    let weak = dashboard.as_weak();
    let mut tray = None;
    dashboard
        .window()
        .on_winit_window_event(move |window, event| {
            if tray.is_none()
                && matches!(event, WindowEvent::RedrawRequested)
                && let Some(result) = window.with_winit_window(tray::create)
            {
                if let (Err(error), Some(dashboard)) = (&result, weak.upgrade()) {
                    dashboard.set_tray_error(format!("System tray unavailable. {error}").into());
                }
                // This closure keeps the icon and window subclass alive until the window closes.
                tray = Some(result.map_err(|_| ()));
            }
            EventResult::Propagate
        });
}

fn bind_chart(dashboard: &Dashboard, chart: &Rc<RefCell<Chart>>) {
    render_chart(dashboard, chart);
    let weak = dashboard.as_weak();
    let grouped_chart = Rc::clone(chart);
    dashboard.on_group_selected(move |index| {
        if let Some(dashboard) = weak.upgrade()
            && dashboard.get_grouping() != index
        {
            let grouping = match index {
                1 => GroupBy::Week,
                2 => GroupBy::Month,
                _ => GroupBy::Day,
            };
            dashboard.set_grouping(index);
            grouped_chart.borrow_mut().group(grouping);
            render_chart(&dashboard, &grouped_chart);
        }
    });

    let weak = dashboard.as_weak();
    let navigated_chart = Rc::clone(chart);
    dashboard.on_navigate(move |action, x, y, scroll| {
        if let Some(dashboard) = weak.upgrade() {
            let action = match action {
                ChartAction::Resize => weight_plot::ChartAction::Resize,
                ChartAction::Pan => weight_plot::ChartAction::Pan,
                ChartAction::Zoom => weight_plot::ChartAction::Zoom,
                ChartAction::Reset => weight_plot::ChartAction::Reset,
            };
            navigated_chart.borrow_mut().navigate(
                action,
                f64::from(x),
                f64::from(y),
                f64::from(scroll),
            );
            render_chart(&dashboard, &navigated_chart);
        }
    });
    let chart = Rc::clone(chart);
    dashboard.on_hover_label(move |x, y, _| {
        chart
            .borrow()
            .hover_label(f64::from(x), f64::from(y))
            .into()
    });
}

fn render_chart(dashboard: &Dashboard, chart: &RefCell<Chart>) {
    let view = chart.borrow().plot(
        f64::from(dashboard.get_plot_width()),
        f64::from(dashboard.get_plot_height()),
    );
    dashboard.set_history_empty(view.samples.is_empty());
    dashboard.set_needs_forecast(view.needs_forecast);
    dashboard.set_has_forecast(view.forecast.is_some());
    dashboard.set_recorded_label(view.series_name.into());
    dashboard.set_recorded_path(path(&view.samples).into());
    dashboard.set_forecast_path(
        view.forecast
            .map(|line| path(&line))
            .unwrap_or_default()
            .into(),
    );
    dashboard.set_samples(model(
        view.samples
            .iter()
            .map(|&[x, y]| ChartPoint {
                x: x as f32,
                y: y as f32,
            })
            .collect(),
    ));
    dashboard.set_dates(chart_labels(view.dates));
    dashboard.set_weights(chart_labels(view.weights));
    dashboard.set_chart_revision(dashboard.get_chart_revision().wrapping_add(1));
}

fn chart_labels(ticks: Vec<Tick>) -> ModelRc<ChartLabel> {
    model(
        ticks
            .into_iter()
            .map(|tick| ChartLabel {
                fraction: tick.fraction as f32,
                title: tick.title.into(),
                major: tick.major,
            })
            .collect(),
    )
}

fn model<T: Clone + 'static>(items: Vec<T>) -> ModelRc<T> {
    ModelRc::from(Rc::new(VecModel::from(items)))
}

fn path(samples: &[[f64; 2]]) -> String {
    use std::fmt::Write as _;
    let mut commands = String::new();
    for (index, &[x, y]) in samples.iter().enumerate() {
        let operation = if index == 0 { 'M' } else { 'L' };
        let _ = write!(commands, "{operation} {:.2} {:.2} ", x * 1000.0, y * 1000.0);
    }
    commands
}
