use super::{Alignment, App, Frame, Modifier, Palette, Paragraph, Rect, Style, text};
use chrono::{Datelike, Days, Local, Months};

pub(super) fn draw(frame: &mut Frame, app: &App, area: Rect, p: &Palette) {
    let selected = app.calendar_day.unwrap();
    let today = Local::now().date_naive();
    let first = selected.with_day(1).unwrap();
    let offset = first.weekday().num_days_from_monday() as u16;
    let count = (first + Months::new(1) - Days::new(1)).day() as u16;
    let weeks = (offset + count).div_ceil(7);
    if area.width < 22 || area.height < weeks + 2 {
        frame.render_widget(Paragraph::new("Resize for month view · Tab list"), area);
        return;
    }
    let loading = if app.month_loading || app.pim_loading {
        " · Loading…"
    } else {
        ""
    };
    let title = format!("{}{loading}", selected.format("%B %Y"));
    let heading = Style::default().fg(p.accent).add_modifier(Modifier::BOLD);
    frame.render_widget(
        Paragraph::new(title)
            .alignment(Alignment::Center)
            .style(heading),
        Rect::new(area.x, area.y, area.width, 1),
    );

    let days = app.month_days();
    let border = Style::default().fg(p.border);
    let height = area.height - 2;
    let rules = height > weeks * 2;
    let available = height - u16::from(rules);
    let x = |col: u16| area.x + ((area.width - 1) as u32 * col as u32 / 7) as u16;
    let y = |row: u16| area.y + 2 + (available as u32 * row as u32 / weeks as u32) as u16;
    for (col, label) in ["Mon", "Tue", "Wed", "Thu", "Fri", "Sat", "Sun"]
        .iter()
        .enumerate()
    {
        let col = col as u16;
        let width = x(col + 1) - x(col) - 1;
        let rect = Rect::new(x(col) + 1, area.y + 1, width, 1);
        frame.render_widget(
            Paragraph::new(&label[..label.len().min(width as usize)])
                .style(if col >= 5 { heading.fg(p.hot) } else { heading })
                .alignment(Alignment::Center),
            rect,
        );
    }
    for row in 0..=weeks {
        if rules {
            let (left, middle, right) = if row == 0 {
                ('┌', '┬', '┐')
            } else if row == weeks {
                ('└', '┴', '┘')
            } else {
                ('├', '┼', '┤')
            };
            let mut line = String::new();
            for col in 0..7 {
                line.push(if col == 0 { left } else { middle });
                line.push_str(&"─".repeat((x(col + 1) - x(col) - 1) as usize));
            }
            line.push(right);
            frame.render_widget(
                Paragraph::new(line).style(border),
                Rect::new(area.x, y(row), area.width, 1),
            );
        }
        if row == weeks {
            break;
        }
        let top = y(row) + u16::from(rules);
        let h = y(row + 1) - top;
        for col in 0..=7 {
            frame.render_widget(
                Paragraph::new("│\n".repeat(h as usize)).style(border),
                Rect::new(x(col), top, 1, h),
            );
            let slot = row * 7 + col;
            if col == 7 || !(offset..offset + count).contains(&slot) {
                continue;
            }
            let index = slot - offset;
            let date = first + Days::new(index.into());
            let entries = &days[index as usize];
            let width = x(col + 1) - x(col) - 1;
            let rect = Rect::new(x(col) + 1, top, width, h);
            let mut label = date.day().to_string();
            if !entries.is_empty() {
                if width >= 6 {
                    label.push_str(&format!(" ·{}", entries.len()));
                } else {
                    label.push('•');
                }
            }
            let style = if date == selected { p.selected } else { p.base };
            let mut number = style.add_modifier(Modifier::BOLD);
            if date == today {
                number = number.add_modifier(Modifier::UNDERLINED);
            }
            if date != selected && (date == today || col >= 5) {
                number = number.fg(p.hot);
            }
            frame.render_widget(Paragraph::new("").style(style), rect);
            frame.render_widget(
                Paragraph::new(label).style(number),
                Rect::new(rect.x, top, width, 1),
            );
            for (i, (event, _)) in entries.iter().take((h - 1) as usize).enumerate() {
                let style = if date == selected {
                    style
                } else {
                    style.fg(p.accent)
                };
                frame.render_widget(
                    Paragraph::new(text(&event.summary)).style(style),
                    Rect::new(rect.x, top + 1 + i as u16, width, 1),
                );
            }
        }
    }
}
