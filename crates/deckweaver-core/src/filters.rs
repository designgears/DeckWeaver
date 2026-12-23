//! PipeWeaver's audio filters: gain, noise removal and the bleep tone on one device.
//!
//! PipeWeaver 0.1.9 has none of this. Later versions report every filter's parameters in the
//! status, which is also how support is told apart from a device that has no filter yet.

use crate::devices::Status;
use pipeweaver_ipc::commands::APICommand;
use pipeweaver_profile::{Filter, FilterType, PWVFilter, PWVFilters};
use pipeweaver_shared::{FilterValue, FilterValueSet};
use std::collections::HashMap;
use std::time::{Duration, Instant};
use ulid::Ulid;

/// How long a value just sent counts as the filter's value before the reported one is trusted.
const SENT_VALUE_TTL: Duration = Duration::from_millis(250);
/// How long to wait for a filter that was just added to be reported, before adding it again.
const ADDED_FILTER_TTL: Duration = Duration::from_secs(5);

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum FilterKind {
    /// Raises or lowers the level, in dB.
    Gain,
    /// Removes background noise. Its amount is how far noise is turned down, in dB.
    Noise,
    /// Replaces the sound with a tone while it is on.
    Bleep,
}

/// The parameter a dial or a pair of keys changes.
struct Amount {
    id: u32,
    symbol: &'static str,
    min: f32,
    max: f32,
}

impl FilterKind {
    pub fn parse(text: &str) -> Option<Self> {
        match text {
            "gain" => Some(Self::Gain),
            "noise" => Some(Self::Noise),
            "bleep" => Some(Self::Bleep),
            _ => None,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Gain => "Gain",
            Self::Noise => "Noise removal",
            Self::Bleep => "Bleep",
        }
    }

    fn plugin(self) -> PWVFilters {
        match self {
            Self::Gain => PWVFilters::Gain,
            Self::Noise => PWVFilters::RNNoise,
            Self::Bleep => PWVFilters::Bleep,
        }
    }

    fn is(self, filter: &Filter) -> bool {
        matches!(
            (&filter.filter, self),
            (FilterType::PWV(PWVFilter { plugin_type, .. }), kind)
                if std::mem::discriminant(plugin_type) == std::mem::discriminant(&kind.plugin())
        )
    }

    fn amount(self) -> Option<Amount> {
        match self {
            Self::Gain => Some(Amount {
                id: 1,
                symbol: "amount",
                min: -36.0,
                max: 36.0,
            }),
            Self::Noise => Some(Amount {
                id: 1,
                symbol: "max_attenuation",
                min: 0.0,
                max: 60.0,
            }),
            Self::Bleep => None,
        }
    }

    /// What a device without the filter sounds like: gain at 0 dB, no noise removal, no bleep.
    fn absent(self) -> FilterValues {
        FilterValues {
            enabled: self == Self::Gain,
            // PipeWeaver's own starting point for noise removal.
            amount: if self == Self::Noise {
                NOISE_AMOUNT
            } else {
                0.0
            },
        }
    }
}

const NOISE_AMOUNT: f32 = 30.0;

#[derive(Debug, Clone, Copy, PartialEq)]
struct FilterValues {
    enabled: bool,
    amount: f32,
}

/// What a key or dial does to a filter.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FilterChange {
    /// Change the amount by this many dB.
    Step(i8),
    Toggle,
    Enable(bool),
}

/// A filter as the renderers draw it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct FilterView {
    pub kind: FilterKind,
    pub enabled: bool,
    /// Gain, or how far noise is turned down, in whole dB.
    pub amount: i8,
}

impl FilterView {
    pub fn amount_text(&self) -> String {
        let sign = match self.amount.signum() {
            // An en dash: the bundled font has no minus sign, and this is as wide as its plus.
            -1 => "\u{2013}",
            1 if self.kind == FilterKind::Gain => "+",
            _ => "",
        };
        format!("{sign}{} dB", self.amount.unsigned_abs())
    }

    /// Where the amount lies in its range, 0.0 to 1.0. Gain has 0 dB in the middle.
    pub fn position(&self) -> f32 {
        self.kind.amount().map_or(0.0, |amount| {
            ((self.amount as f32 - amount.min) / (amount.max - amount.min)).clamp(0.0, 1.0)
        })
    }
}

/// Why a filter can't be used, or how it is set.
pub(crate) fn view(
    status: &Status,
    device_id: &str,
    kind: FilterKind,
) -> Result<FilterView, &'static str> {
    if status.audio.filter_config.is_none() {
        return Err("Update PipeWeaver");
    }
    let found = find(status, device_id, kind);
    if found.as_ref().is_some_and(|found| found.failed) {
        return Err("Filter not working");
    }
    let values = found.map_or(kind.absent(), |found| found.values);
    Ok(FilterView {
        kind,
        enabled: values.enabled,
        amount: values.amount.round() as i8,
    })
}

/// A filter that is on a device.
struct Found {
    id: Ulid,
    values: FilterValues,
    failed: bool,
    enabled_id: u32,
    amount_id: u32,
}

fn find(status: &Status, device_id: &str, kind: FilterKind) -> Option<Found> {
    let filter = status
        .device_filters(device_id)?
        .iter()
        .find(|filter| kind.is(filter))?;
    let config = status.audio.filter_config.as_ref()?.get(&filter.id);
    let parameter = |symbol| {
        config?
            .parameters
            .iter()
            .find(|parameter| parameter.symbol == symbol)
    };
    let enabled = parameter("enabled");
    let amount = kind.amount();
    let amount = amount.as_ref().and_then(|amount| parameter(amount.symbol));
    let absent = kind.absent();
    Some(Found {
        id: filter.id,
        values: FilterValues {
            enabled: enabled
                .and_then(|parameter| parameter.value()?.as_bool())
                .unwrap_or(absent.enabled),
            amount: amount
                .and_then(|parameter| parameter.value()?.as_f64())
                .map_or(absent.amount, |amount| amount as f32),
        },
        failed: config.is_some_and(|config| config.failed()),
        enabled_id: enabled.map_or(0, |parameter| parameter.id),
        amount_id: amount.map_or(1, |parameter| parameter.id),
    })
}

struct Sent {
    id: Ulid,
    values: FilterValues,
    at: Instant,
}

/// Filter values sent to PipeWeaver that it may not have reported back yet.
///
/// The same reason as for volumes: a quickly turned dial sends the next step before the previous
/// one is echoed. And a filter that was just added must not be added a second time by the next
/// press, or by the release of a bleep key.
#[derive(Default)]
pub(crate) struct SentFilters(HashMap<(Ulid, FilterKind), Sent>);

impl SentFilters {
    /// The commands that make `change`, adding the filter first when the device doesn't have it.
    pub fn build(
        &mut self,
        status: &Status,
        device_id: &str,
        kind: FilterKind,
        change: FilterChange,
    ) -> Vec<APICommand> {
        let Ok(device) = device_id.parse::<Ulid>() else {
            return Vec::new();
        };
        if status.audio.filter_config.is_none() || status.get_device(device_id, None).is_none() {
            return Vec::new();
        }

        let found = find(status, device_id, kind);
        let trusted = if found.is_some() {
            SENT_VALUE_TTL
        } else {
            ADDED_FILTER_TTL
        };
        let sent = self
            .0
            .get(&(device, kind))
            .filter(|sent| sent.at.elapsed() < trusted);

        let known = match (&found, sent) {
            (Some(found), Some(sent)) if sent.id == found.id => Some((found.id, sent.values)),
            (Some(found), _) => Some((found.id, found.values)),
            (None, Some(sent)) => Some((sent.id, sent.values)),
            (None, None) => None,
        };
        let current = known.map_or(kind.absent(), |(_, values)| values);

        let mut next = current;
        let steps = match change {
            FilterChange::Enable(false) if known.is_none() => return Vec::new(),
            FilterChange::Enable(enabled) => {
                next.enabled = enabled;
                false
            }
            FilterChange::Toggle => {
                next.enabled = !current.enabled;
                false
            }
            FilterChange::Step(delta) => {
                let Some(amount) = kind.amount() else {
                    return Vec::new();
                };
                next.amount = (current.amount + delta as f32).clamp(amount.min, amount.max);
                true
            }
        };

        let id = known.map_or_else(Ulid::generate, |(id, _)| id);
        let (enabled_id, amount_id) = found.map_or_else(
            || (0, kind.amount().map_or(1, |amount| amount.id)),
            |found| (found.enabled_id, found.amount_id),
        );
        let enabled = FilterValue::Bool(next.enabled);
        let amount = FilterValue::Float32(next.amount);
        let commands = if known.is_none() {
            // Added with PipeWeaver's defaults, whatever values the request holds.
            let mut values = vec![FilterValueSet {
                id: enabled_id,
                value: enabled,
            }];
            if steps {
                values.push(FilterValueSet {
                    id: amount_id,
                    value: amount,
                });
            }
            let filter = Filter {
                id,
                filter: FilterType::PWV(PWVFilter {
                    plugin_type: kind.plugin(),
                    values: HashMap::new(),
                }),
            };
            vec![
                APICommand::AddFilterToNode(device, filter),
                APICommand::SetFilterValues(id, values),
            ]
        } else if steps {
            vec![APICommand::SetFilterValue(id, amount_id, amount)]
        } else {
            vec![APICommand::SetFilterValue(id, enabled_id, enabled)]
        };

        self.0.insert(
            (device, kind),
            Sent {
                id,
                values: next,
                at: Instant::now(),
            },
        );
        commands
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::{Value, json};

    const MIC: &str = "01HZX0000000000000000000M1";
    const FILTER: &str = "01HZX0000000000000000000F1";

    /// A microphone with `filters` on it, whose reported state is `config`.
    fn status(filters: Value, config: Option<Value>) -> Status {
        let mut document = serde_json::to_value(Status::default()).unwrap();
        document["audio"]["profile"]["devices"]["sources"]["virtual_devices"] = json!([{
            "description": {
                "id": MIC, "name": "Mic", "colour": { "red": 1, "green": 2, "blue": 3 }
            },
            "mute_states": { "mute_state": [], "mute_targets": { "TargetA": [], "TargetB": [] } },
            "volumes": { "volume": { "A": 50, "B": 50 }, "volumes_linked": null },
            "filters": filters,
        }]);
        if let Some(config) = config {
            document["audio"]["filter_config"] = config;
        }
        Status::from_document(&document).expect("a readable status")
    }

    fn with_gain(enabled: bool, amount: f32) -> Status {
        let parameters = json!([
            { "id": 0, "symbol": "enabled", "value": { "Bool": enabled } },
            { "id": 7, "symbol": "amount", "value": { "Float32": amount } },
        ]);
        status(
            json!([
                { "id": MIC, "filter": { "PWV": { "plugin_type": "Bleep", "values": {} } } },
                { "id": FILTER, "filter": { "PWV": { "plugin_type": "Gain", "values": {} } } },
            ]),
            Some(json!({ FILTER: { "state": "Running", "parameters": parameters } })),
        )
    }

    fn wire(commands: Vec<APICommand>) -> Value {
        serde_json::to_value(commands).unwrap()
    }

    #[test]
    fn a_reported_filter_is_shown_and_changed() {
        let status = with_gain(true, 3.4);
        let view = view(&status, MIC, FilterKind::Gain).unwrap();
        assert_eq!((view.enabled, view.amount), (true, 3));
        assert_eq!(view.amount_text(), "+3 dB");

        let mut sent = SentFilters::default();
        let mut change = |change| wire(sent.build(&status, MIC, FilterKind::Gain, change));
        // By the id it reports, and two quick steps add up.
        assert_eq!(
            change(FilterChange::Step(2)),
            json!([{ "SetFilterValue": [FILTER, 7, { "Float32": 5.4_f32 }] }])
        );
        assert_eq!(
            change(FilterChange::Step(100)),
            json!([{ "SetFilterValue": [FILTER, 7, { "Float32": 36.0 }] }])
        );
        assert_eq!(
            change(FilterChange::Toggle),
            json!([{ "SetFilterValue": [FILTER, 0, { "Bool": false }] }])
        );
    }

    #[test]
    fn an_old_value_is_not_built_on() {
        let status = with_gain(true, 0.0);
        let mut sent = SentFilters::default();
        sent.build(&status, MIC, FilterKind::Gain, FilterChange::Step(9));
        for sent in sent.0.values_mut() {
            sent.at -= SENT_VALUE_TTL;
        }
        assert_eq!(
            wire(sent.build(&status, MIC, FilterKind::Gain, FilterChange::Step(1))),
            json!([{ "SetFilterValue": [FILTER, 7, { "Float32": 1.0 }] }])
        );
    }

    /// Pressing and quickly releasing a bleep key must add one filter and switch that one off.
    #[test]
    fn a_missing_filter_is_added_once() {
        let status = status(json!([]), Some(json!({})));
        let mut sent = SentFilters::default();
        let mut enable =
            |on| wire(sent.build(&status, MIC, FilterKind::Bleep, FilterChange::Enable(on)));
        assert_eq!(enable(false), json!([]), "nothing to switch off");

        let pressed = enable(true);
        let id = pressed[0]["AddFilterToNode"][1]["id"].clone();
        assert_eq!(
            pressed,
            json!([
                { "AddFilterToNode": [MIC, {
                    "id": id, "filter": { "PWV": { "plugin_type": "Bleep", "values": {} } }
                }] },
                { "SetFilterValues": [id, [{ "id": 0, "value": { "Bool": true } }]] },
            ])
        );
        assert_eq!(
            enable(false),
            json!([{ "SetFilterValue": [id, 0, { "Bool": false }] }])
        );
    }

    /// Setting how much noise to remove doesn't switch the removal on.
    #[test]
    fn a_step_leaves_a_new_filter_off() {
        let status = status(json!([]), Some(json!({})));
        let commands =
            SentFilters::default().build(&status, MIC, FilterKind::Noise, FilterChange::Step(5));
        assert_eq!(
            wire(commands)[1]["SetFilterValues"][1],
            json!([
                { "id": 0, "value": { "Bool": false } },
                { "id": 1, "value": { "Float32": 35.0 } },
            ])
        );
    }

    #[test]
    fn nothing_is_sent_to_a_version_without_filters() {
        let status = status(json!([]), None);
        assert_eq!(
            view(&status, MIC, FilterKind::Gain),
            Err("Update PipeWeaver")
        );
        let mut sent = SentFilters::default();
        for change in [FilterChange::Toggle, FilterChange::Step(1)] {
            let commands = sent.build(&status, MIC, FilterKind::Gain, change);
            assert_eq!(wire(commands), json!([]));
        }
    }

    #[test]
    fn a_filter_that_failed_says_so() {
        let filters =
            json!([{ "id": FILTER, "filter": { "PWV": { "plugin_type": "Gain", "values": {} } } }]);
        for (state, works) in [
            (json!("Running"), true),
            (json!("Stopped"), true),
            (json!("SomethingNew"), true),
            (json!("NotFound"), false),
            (json!({ "Error": "no" }), false),
        ] {
            let config = json!({ FILTER: { "state": state } });
            let status = status(filters.clone(), Some(config));
            assert_eq!(view(&status, MIC, FilterKind::Gain).is_ok(), works);
        }
    }

    #[test]
    fn gain_has_its_zero_in_the_middle() {
        let view = |kind, amount| FilterView {
            kind,
            enabled: true,
            amount,
        };
        assert_eq!(view(FilterKind::Gain, 0).position(), 0.5);
        assert_eq!(view(FilterKind::Gain, 0).amount_text(), "0 dB");
        assert_eq!(view(FilterKind::Gain, -36).position(), 0.0);
        assert_eq!(view(FilterKind::Gain, -3).amount_text(), "\u{2013}3 dB");
        assert_eq!(view(FilterKind::Noise, 60).position(), 1.0);
        assert_eq!(view(FilterKind::Noise, 40).amount_text(), "40 dB");
    }
}
