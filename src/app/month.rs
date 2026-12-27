use super::{App, Overlay, Request, View};
use crate::pim::{Event, EventOccurrence, display_date};
use chrono::{Datelike, Days, Local, Months, NaiveDate};
use crossterm::event::{KeyCode, KeyEvent};

impl App {
    pub(crate) fn in_month(&self) -> bool {
        self.view == View::Calendar && self.calendar_day.is_some()
    }

    pub(super) fn month_start(&self) -> Option<NaiveDate> {
        self.calendar_day?.with_day(1)
    }

    pub(super) fn load_month(&mut self) {
        self.month_entries.clear();
        // Only one expansion at a time. Its receipt retries the latest month
        // if the user paged again or a new PIM snapshot arrived meanwhile.
        if let Some(first) = self.month_start()
            && !self.month_loading
            && !self.calendar_events.is_empty()
        {
            self.month_loading = self
                .tx
                .try_send(Request::Month {
                    generation: self.pim_generation,
                    first,
                    events: self.calendar_events.clone(),
                })
                .is_ok();
            if !self.month_loading {
                self.notify("Cannot load month · :reload to retry");
            }
        }
    }

    pub(super) fn month_key(&mut self, key: KeyEvent) -> bool {
        if !key.modifiers.is_empty() {
            return false;
        }
        if key.code == KeyCode::Tab {
            self.calendar_day = self
                .calendar_day
                .is_none()
                .then(|| Local::now().date_naive());
            self.load_month();
            return true;
        }
        let Some(day) = self.calendar_day else {
            return false;
        };
        let next = match key.code {
            KeyCode::Left => day.pred_opt(),
            KeyCode::Right => day.succ_opt(),
            KeyCode::Up => day.checked_sub_days(Days::new(7)),
            KeyCode::Down => day.checked_add_days(Days::new(7)),
            KeyCode::PageUp => day.checked_sub_months(Months::new(1)),
            KeyCode::PageDown => day.checked_add_months(Months::new(1)),
            KeyCode::Home => Some(Local::now().date_naive()),
            _ => return false,
        };
        if let Some(next) = next.filter(|d| (1..=9999).contains(&d.year())) {
            self.calendar_day = Some(next);
            if next.month() != day.month() || next.year() != day.year() {
                self.load_month();
            }
        }
        true
    }

    pub(crate) fn month_days(&self) -> [Vec<(&Event, &EventOccurrence)>; 31] {
        let mut days = std::array::from_fn(|_| Vec::new());
        let Some(first) = self.month_start() else {
            return days;
        };
        let last = first + Months::new(1) - Days::new(1);
        let query = self.filter.to_lowercase();
        for (index, occurrence) in &self.month_entries {
            let event = &self.calendar_events[*index];
            if !query.is_empty()
                && ![
                    &event.collection,
                    &event.collection_label,
                    &event.summary,
                    &occurrence.start,
                    &event.location,
                    &event.description,
                ]
                .iter()
                .any(|value| value.to_lowercase().contains(&query))
            {
                continue;
            }
            let date = |value: &str| NaiveDate::parse_from_str(value.get(..8)?, "%Y%m%d").ok();
            let Some(start) = date(&occurrence.start) else {
                continue;
            };
            let mut end = date(&occurrence.end).unwrap_or(start);
            // DTEND is exclusive, including timed events ending at midnight.
            if occurrence.end.len() == 8
                || occurrence.end.trim_end_matches('Z').ends_with("T000000")
            {
                end = end - Days::new(1);
            }
            let from = first.max(start);
            let to = last.min(end.max(start));
            if from <= to {
                for day in from.day0()..=to.day0() {
                    days[day as usize].push((event, occurrence));
                }
            }
        }
        days
    }

    pub(super) fn open_day(&mut self) {
        if self.month_loading || self.pim_loading {
            self.notify("Loading calendar…");
            return;
        }
        let day = self.calendar_day.unwrap();
        let days = self.month_days();
        let entries = &days[day.day0() as usize];
        let mut body = format!("{}\n\n", day.format("%A, %d %B %Y"));
        if entries.is_empty() {
            body.push_str("No events\n");
        }
        for (event, occurrence) in entries {
            body.push_str(&format!(
                "{} · {}\n{} → {}\n{}\n\n",
                event.summary,
                event.collection_label,
                display_date(&occurrence.start),
                display_date(&occurrence.end),
                event.location
            ));
        }
        body.push_str("\nEsc close");
        self.help_scroll = 0;
        self.overlay = Some(Overlay::PimDetails(crate::mime::terminal_text(&body)));
    }
}
