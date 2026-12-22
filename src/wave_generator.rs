use crate::waveform::Peak;
use gstreamer as gst;
use gstreamer::prelude::*;
use gtk::glib;
use std::path::Path;

pub fn generate_waveform_blocking(uri: &Path) -> Option<Vec<Peak>> {
    let _ = gst::init();

    let pipeline_str = "uridecodebin name=uridecodebin ! audioconvert ! audio/x-raw,channels=2 ! level name=level interval=250000000 ! fakesink name=faked";

    let pipeline = gst::parse::launch(pipeline_str).ok()?;

    let pipeline_bin = pipeline.downcast_ref::<gst::Bin>()?;

    let uridecodebin = pipeline_bin.by_name("uridecodebin")?;
    uridecodebin.set_property("uri", uri);

    let level = pipeline_bin.by_name("level")?;
    level.set_property("post-messages", true);

    let fakesink = pipeline_bin.by_name("faked")?;
    fakesink.set_property("qos", false);
    fakesink.set_property("sync", false);

    let mut peaks = Vec::new();

    let bus = match pipeline.bus() {
        Some(bus) => bus,
        None => {
            eprintln!("Failed to get pipeline bus");
            return None;
        }
    };

    pipeline.set_state(gst::State::Playing).ok();

    loop {
        let msg = bus.timed_pop_filtered(
            gst::ClockTime::from_mseconds(100),
            &[
                gst::MessageType::Eos,
                gst::MessageType::Error,
                gst::MessageType::Element,
            ],
        );

        if let Some(msg) = msg {
            match msg.view() {
                gst::MessageView::Eos(_) => break,
                gst::MessageView::Error(err) => {
                    eprintln!("Pipeline error: {:?}", err.debug());
                    break;
                }
                gst::MessageView::Element(element) => {
                    if let Some(s) = element.structure() {
                        if !s.has_name("level") {
                            continue;
                        }
                        if let Ok(peak_val) = s.get::<&glib::ValueArray>("peak") {
                            let left = if !peak_val.is_empty() {
                                peak_val[0].get::<f64>().unwrap_or(0.0)
                            } else {
                                0.0
                            };
                            let right = if peak_val.len() > 1 {
                                peak_val[1].get::<f64>().unwrap_or(0.0)
                            } else {
                                0.0
                            };
                            let peak1 = f64::powf(10.0, left / 20.0);
                            let peak2 = f64::powf(10.0, right / 20.0);
                            peaks.push(Peak {
                                left: peak1,
                                right: peak2,
                            });
                        }
                    }
                }
                _ => {}
            }
        }
    }

    pipeline.set_state(gst::State::Null).ok();

    if peaks.is_empty() {
        eprintln!("No peaks were generated");
        None
    } else {
        Some(peaks)
    }
}
