use super::{App, draw::*};
use crate::history::{Cause, RESOURCES as KEYS, Sample};
use windows_sys::Win32::Graphics::Gdi::{DT_CENTER, DT_RIGHT};

const COLORS: [u32; 4] = [0x74b7f4, 0x7bc7a0, 0xb19bdf, 0xe9bb6a];
const NAMES: [&str; 4] = ["Процессор", "Видеокарта", "Память", "Диск"];
const LEFT: i32 = 152;
const RIGHT: i32 = 1079;
const BASE: i32 = 88;
const STEP: i32 = 73;
const BOTTOM: i32 = BASE + 4 * STEP;
const SPLIT: i32 = 680;
const COL: [(i32, i32, &str); 4] = [
    (284, 96, "CPU"),
    (380, 75, "GPU"),
    (455, 101, "ОЗУ, МиБ"),
    (556, 124, "I/O, МиБ/с"),
];
pub const PAGE: usize = 8;
const ROW: i32 = 456;
const HEIGHT: i32 = 32;
const TOOLS: [(i32, i32, &str); 3] = [
    (678, 154, "Сохранить отчёт"),
    (834, 132, "Настройки"),
    (968, 112, "В трей"),
];
fn index(c: Cause) -> Option<usize> {
    KEYS.iter().position(|k| *k == c)
}
fn value(s: &Sample, i: usize) -> Option<f64> {
    s.loads()[i]
}
fn pct(v: Option<f64>) -> String {
    v.map_or("—".into(), |x| format!("{x:.1}%"))
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Action {
    Mark,
    Earlier(u64),
    Hotkey,
    Details,
    Journal,
    Save,
    Settings,
    Tray,
    Live,
    Span(u64),
    Chart(i32),
    Sort(Cause),
    Event(usize),
    Prev,
    Next,
    Auto,
    Check,
    Back,
    None,
}

impl App {
    fn earlier(&self) -> Option<&Sample> {
        if !self.details {
            return None;
        }
        self.history.preceding_spike(self.selected?)
    }

    pub fn hit(&self, x: i32, y: i32) -> Action {
        use Action::*;
        if (0..48).contains(&y) {
            for (i, (a, w, _)) in TOOLS.into_iter().enumerate() {
                if (a..a + w).contains(&x) {
                    return [Save, Settings, Tray][i];
                }
            }
            if !self.settings {
                if (LEFT..LEFT + 210).contains(&x) {
                    return Span([1, 5, 30][((x - LEFT) / 70) as usize]);
                }
                if (380..482).contains(&x) {
                    return Live;
                }
                if (490..669).contains(&x) {
                    return Mark;
                }
            }
        }
        if self.settings {
            return match (x, y) {
                (24..=170, 66..=110) => Back,
                (779..=1032, 156..=196) if !self.demo => Auto,
                (779..=1032, 300..=344) if !self.demo => Hotkey,
                (818..=1032, 211..=249) if !self.demo => Check,
                _ => None,
            };
        }
        match (x, y) {
            (LEFT..=RIGHT, 48..BOTTOM) => Chart(x),
            (365..SPLIT, BOTTOM..424) => self.earlier().map_or(None, |s| Earlier(s.timestamp_ms)),
            (284..SPLIT, 424..ROW) => {
                for (i, (a, w, _)) in COL.iter().enumerate() {
                    if x >= *a && x < a + w {
                        return Sort(KEYS[i]);
                    }
                }
                None
            }
            (681..=861, BOTTOM..424) => Journal,
            (862..=997, BOTTOM..424) if !self.history.samples.is_empty() => Details,
            (SPLIT..=1079, BOTTOM..712) if self.details => None,
            (1000..=1035, BOTTOM..424) if self.page > 0 => Prev,
            (1036..=1079, BOTTOM..424) if (self.page + 1) * PAGE < self.history.events.len() => {
                Next
            }
            (SPLIT..=1079, ROW..712) => {
                let i = self.page * PAGE + ((y - ROW) / HEIGHT) as usize;
                if i < self.history.events.len() {
                    Event(i)
                } else {
                    None
                }
            }
            _ => None,
        }
    }

    fn range(&self) -> (u64, u64) {
        let Some(last) = self.history.samples.back() else {
            return (0, 1);
        };
        let end = last.timestamp_ms;
        let start = end
            .saturating_sub(self.minutes * 60000)
            .max(self.history.samples[0].timestamp_ms);
        (start, end.max(start + 1))
    }
    pub fn chart_click(&mut self, x: i32) {
        let (start, end) = self.range();
        let time =
            start + (end - start) * (x.clamp(LEFT, RIGHT) - LEFT) as u64 / (RIGHT - LEFT) as u64;
        self.selected = self
            .history
            .samples
            .iter()
            .min_by_key(|s| s.timestamp_ms.abs_diff(time))
            .map(|s| s.timestamp_ms);
    }

    fn toolbar(&self, c: &mut Canvas) {
        c.rect(0, 0, 1080, 48, 0, PANEL);
        for (i, (y, h)) in [(22, 10), (16, 16), (10, 28), (19, 13)]
            .into_iter()
            .enumerate()
        {
            c.rect(
                19 + i as i32 * 6,
                y,
                4,
                h,
                0,
                if i == 2 { ACCENT } else { TXT },
            );
        }
        c.text(52, 13, 98, 21, TXT, true, "WhyLag");
        c.divider(LEFT, 0, 48, EDGE);
        if !self.settings {
            for (i, m) in [1, 5, 30].into_iter().enumerate() {
                let x = LEFT + i as i32 * 70;
                let active = self.minutes == m;
                if self.hover == Action::Span(m) {
                    c.rect(x + 3, 7, 64, 34, 4, EDGE)
                }
                c.print(
                    x,
                    17,
                    70,
                    14,
                    if active { TXT } else { SUB },
                    active,
                    &format!("{m} мин"),
                    DT_CENTER,
                );
                if active {
                    c.rect(x + 11, 45, 48, 3, 0, ACCENT)
                }
            }
            c.divider(372, 14, 20, EDGE);
            if self.hover == Action::Live {
                c.rect(380, 7, 101, 34, 4, EDGE)
            }
            let fg = if self.selected.is_none() { TXT } else { ACCENT };
            c.line(&[(397, 19), (403, 24), (397, 29)], 2, fg);
            c.divider(406, 18, 12, fg);
            c.text(416, 17, 64, 14, fg, false, "Сейчас");
            c.divider(487, 14, 20, EDGE);
            if self.hover == Action::Mark {
                c.rect(491, 7, 177, 34, 4, EDGE)
            }
            let x = if self.hotkey { 505 } else { 543 };
            c.line(
                &[(x, 31), (x, 16), (x + 11, 16), (x + 11, 24), (x, 24)],
                1,
                ACCENT,
            );
            c.text(x + 21, 17, 63, 14, TXT, false, "Метка");
            if self.hotkey {
                c.text(583, 18, 87, 13, MUTED, false, "Ctrl+Alt+F8");
            }
        }
        for (i, (x, w, name)) in TOOLS.into_iter().enumerate() {
            let on = self.hover == [Action::Save, Action::Settings, Action::Tray][i]
                || (i == 1 && self.settings);
            if on {
                c.rect(x + 2, 7, w - 4, 34, 4, EDGE);
            }
            let fg = if on { TXT } else { SUB };
            c.text(x + 38, 17, w - 40, 14, fg, false, name);
            let x = x + 14;
            match i {
                0 => {
                    c.divider(x + 7, 15, 12, fg);
                    c.line(&[(x + 2, 22), (x + 7, 27), (x + 12, 22)], 1, fg);
                    c.line(&[(x, 27), (x, 31), (x + 14, 31), (x + 14, 27)], 1, fg);
                }
                1 => {
                    for (y, d) in [(18, 4), (24, 11), (30, 6)] {
                        c.rule(x, y, 16, fg);
                        c.rect(x + d - 1, y - 2, 3, 5, 0, fg);
                    }
                }
                _ => {
                    c.line(&[(x, 20), (x + 7, 27), (x + 14, 20)], 1, fg);
                    c.rule(x, 31, 15, fg)
                }
            }
        }
        c.rule(0, 47, 1080, EDGE);
    }

    pub fn draw(&self, c: &mut Canvas) {
        self.toolbar(c);
        let current = self
            .selected
            .and_then(|t| self.history.find(t))
            .or_else(|| self.history.samples.back());
        if self.settings {
            self.preferences(c)
        } else {
            self.plot(c, current);
            self.tables(c, current);
        }
        c.rect(0, 712, 1080, 36, 0, PANEL);
        c.rule(0, 712, 1080, EDGE);
        c.rect(20, 726, 8, 8, 4, if self.demo { ACCENT } else { GREEN });
        c.text(
            37,
            723,
            112,
            14,
            TXT,
            false,
            if self.demo {
                "Деморежим"
            } else {
                "Запись"
            },
        );
        c.divider(LEFT, 721, 18, EDGE);
        if let Some(s) = current {
            c.text(
                171,
                723,
                225,
                14,
                SUB,
                false,
                &format!("Задержка таймера   {} мс", s.delay_ms),
            );
        }
        let hint = if !self.notice.is_empty() {
            &self.notice
        } else if self.settings {
            "Esc   Вернуться к графикам"
        } else if self.selected.is_some() {
            "Влево / вправо    По секундам          Esc    К текущим данным"
        } else {
            "Выберите момент на графике или в журнале"
        };
        c.text(403, 723, 555, 14, SUB, false, hint);
        c.print(
            953,
            723,
            108,
            14,
            MUTED,
            false,
            concat!("v", env!("CARGO_PKG_VERSION")),
            DT_RIGHT,
        );
    }

    fn plot(&self, c: &mut Canvas, current: Option<&Sample>) {
        let (start, end) = self.range();
        let xpos = |t: u64| {
            LEFT + ((t.saturating_sub(start)) * (RIGHT - LEFT) as u64 / (end - start)) as i32
        };
        let samples: Vec<_> = self
            .history
            .samples
            .iter()
            .filter(|s| s.timestamp_ms >= start)
            .collect();
        c.rect(LEFT, BASE, 1080 - LEFT, BOTTOM - BASE, 0, TRACK);
        c.text(19, 61, 125, 14, SUB, false, "Нагрузка");
        let cursor = self.selected.filter(|t| *t >= start).map(xpos);
        let flag = cursor.map(|x| x.clamp(LEFT + 46, RIGHT - 46));
        let mut last_x = -200;
        for i in 0..=30 {
            let time = start + (end - start) * i / 30;
            let x = xpos(time);
            c.divider(
                x,
                if i % 5 == 0 { 79 } else { 84 },
                if i % 5 == 0 { 9 } else { 4 },
                EDGE,
            );
            if i % 5 != 0 {
                continue;
            }
            c.divider(x, BASE, BOTTOM - BASE, GRID);
            if let Some(s) = samples.iter().min_by_key(|s| s.timestamp_ms.abs_diff(time)) {
                let label_x = xpos(s.timestamp_ms).clamp(LEFT + 44, RIGHT - 44);
                if label_x - last_x > 90 && flag.is_none_or(|f| (f - label_x).abs() > 90) {
                    c.number(label_x - 38, 60, 71, 14, SUB, &s.time);
                    last_x = label_x;
                }
            }
        }
        for i in 0..4 {
            let y = BASE + i as i32 * STEP;
            let bottom = y + STEP - 3;
            let ypos = |v: f64| bottom - (v * 0.67).round() as i32;
            let color = COLORS[i];
            c.rule(0, y, 1080, EDGE);
            c.rule(LEFT, y + STEP / 2, RIGHT - LEFT, GRID);
            c.rect(18, y + 17, 9, 9, 1, color);
            c.text(36, y + 14, 115, 14, SUB, false, NAMES[i]);
            let v = current.and_then(|s| value(s, i));
            let amount = pct(v);
            c.text(18, y + 34, 129, 23, TXT, true, &amount);
            let mut line = vec![];
            let mut last = start;
            let mut any = false;
            for s in &samples {
                let val = value(s, i);
                if s.timestamp_ms - last > 2500 || val.is_none() {
                    c.trace(&line, bottom, color);
                    line.clear();
                }
                if let Some(v) = val {
                    line.push((xpos(s.timestamp_ms), ypos(v)));
                    any = true;
                }
                last = s.timestamp_ms;
            }
            c.trace(&line, bottom, color);
            if !any {
                c.rect(LEFT + 15, y + 22, 220, 28, 0, TRACK);
                c.text(
                    LEFT + 23,
                    y + 29,
                    211,
                    14,
                    MUTED,
                    false,
                    if current.is_none() {
                        "Ожидание замера"
                    } else {
                        "Счётчик недоступен"
                    },
                );
            }
        }
        c.divider(LEFT, 48, BOTTOM - 48, EDGE);
        for e in self.history.events.iter().filter(|e| e.end >= start) {
            let x = xpos(e.peak);
            if let Some(i) = index(e.cause) {
                let y = BASE + i as i32 * STEP + 2;
                let left = xpos(e.start);
                let width = (xpos(e.end) - left + 2).max(4).min(1080 - left);
                c.rect(left, y, width, 3, 0, ACCENT);
            } else if e.cause == Cause::Marker {
                c.divider(x, BASE - 10, 15, ACCENT);
                c.rect(
                    if x > RIGHT - 9 { x - 9 } else { x },
                    BASE - 10,
                    10,
                    6,
                    0,
                    ACCENT,
                );
            } else {
                for y in (BASE..BOTTOM).step_by(7) {
                    c.divider(x, y, 3, RED)
                }
                c.rect(x - 3, BASE - 4, 7, 7, 0, RED);
            }
        }
        if let (Some(x), Some(f), Some(s)) = (cursor, flag, current) {
            c.divider(x, 76, BOTTOM - 76, ACCENT);
            c.rect(f - 43, 54, 86, 25, 3, ACCENT);
            c.print(f - 43, 59, 86, 14, BG, true, &s.time, DT_CENTER);
            for i in 0..4 {
                if let Some(v) = value(s, i) {
                    let y = BASE + (i as i32 + 1) * STEP - 3 - (v * 0.67).round() as i32;
                    c.rect(x - 5, y - 5, 11, 11, 6, TRACK);
                    c.rect(x - 3, y - 3, 7, 7, 4, ACCENT);
                }
            }
        }
    }

    fn tables(&self, c: &mut Canvas, current: Option<&Sample>) {
        c.rect(0, BOTTOM, 1080, 44, 0, PANEL);
        c.rule(0, BOTTOM, 1080, EDGE);
        c.text(19, 393, 120, 17, TXT, true, "Процессы");
        if let Some(s) = current {
            c.number(
                123,
                394,
                84,
                16,
                if self.selected.is_some() { ACCENT } else { SUB },
                &s.time,
            );
        }
        if let Some(s) = self.earlier() {
            if self.hover == Action::Earlier(s.timestamp_ms) {
                c.rect(367, 386, 308, 32, 3, EDGE);
            }
            let kind = if s.delay_ms >= 300 {
                "Задержка"
            } else {
                "Высокая нагрузка"
            };
            c.print(
                370,
                394,
                292,
                15,
                ACCENT,
                false,
                &format!("←  {kind} до метки в {}", s.time),
                DT_RIGHT,
            );
        }
        for (x, w, action, label, active) in [
            (
                681,
                181,
                Action::Journal,
                format!("Журнал ({})", self.history.events.len()),
                !self.details,
            ),
            (862, 136, Action::Details, "Разбор".into(), self.details),
        ] {
            if self.hover == action {
                c.rect(x + 4, 386, w - 8, 32, 3, EDGE);
            }
            c.print(
                x,
                393,
                w,
                17,
                if active { TXT } else { SUB },
                active,
                &label,
                DT_CENTER,
            );
            if active {
                c.rect(x + 15, 421, w - 30, 3, 0, ACCENT);
            }
        }
        if !self.details && self.history.events.len() > PAGE {
            for (action, x, d, active) in [
                (Action::Prev, 1017, -1, self.page > 0),
                (
                    Action::Next,
                    1055,
                    1,
                    (self.page + 1) * PAGE < self.history.events.len(),
                ),
            ] {
                if self.hover == action {
                    c.rect(x - 15, 387, 30, 30, 3, EDGE)
                }
                c.line(
                    &[(x - 3 * d, 397), (x + 2 * d, 402), (x - 3 * d, 407)],
                    2,
                    if active { TXT } else { EDGE },
                );
            }
        }
        c.text(19, 433, 120, 14, SUB, false, "Имя процесса");
        c.print(200, 433, 71, 14, SUB, false, "PID", DT_RIGHT);
        for (i, (x, w, name)) in COL.into_iter().enumerate() {
            let on = KEYS[i] == self.sort;
            if on || self.hover == Action::Sort(KEYS[i]) {
                c.rect(x, 424, w, 32, 0, EDGE)
            }
            if on {
                c.line(&[(x + 8, 439), (x + 12, 443), (x + 16, 439)], 1, ACCENT);
                c.rect(x, ROW, w, 712 - ROW, 0, 0x1e1f21);
            }
            c.print(
                x + 17,
                433,
                w - 29,
                14,
                if on { TXT } else { SUB },
                false,
                name,
                DT_RIGHT,
            );
        }
        let width = if self.details { SPLIT } else { 1080 };
        c.rule(0, ROW - 1, width, EDGE);
        for i in 1..PAGE as i32 {
            c.rule(0, ROW + i * HEIGHT - 1, width, GRID);
        }
        if let Some(s) = current {
            let rows = s.ranked(self.sort);
            if rows.is_empty() {
                c.text(19, 474, 620, 14, SUB, false, "Нет данных о процессах");
            }
            for (i, p) in rows.iter().take(PAGE).enumerate() {
                let y = ROW + i as i32 * HEIGHT + 9;
                c.text(19, y - 1, 185, 15, TXT, false, &p.name);
                c.number(202, y, 69, 14, MUTED, &p.pid.to_string());
                let fmt = [
                    pct(Some(p.cpu)),
                    pct(p.gpu),
                    p.ram_mib.to_string(),
                    format!("{:.1}", p.io_mib_s),
                ];
                for (k, (x, w, _)) in COL.into_iter().enumerate() {
                    let on = KEYS[k] == self.sort;
                    if on {
                        let metric = |proc: &crate::history::Process| match self.sort {
                            Cause::Ram => proc.ram_mib as f64,
                            Cause::Disk => proc.io_mib_s,
                            Cause::Gpu => proc.gpu.unwrap_or_default(),
                            _ => proc.cpu,
                        };
                        let max = if k < 2 {
                            100.
                        } else {
                            metric(rows[0]).max(0.01)
                        };
                        let len = ((w - 8) as f64 * metric(p) / max).round() as i32;
                        if len > 0 {
                            c.rect(
                                x + 4,
                                y - 5,
                                len,
                                23,
                                0,
                                [0x273c51, 0x253d32, 0x39314b, 0x463926][k],
                            );
                        }
                    }
                    c.number(x + 3, y, w - 15, 15, if on { TXT } else { SUB }, &fmt[k]);
                }
            }
        }
        c.divider(SPLIT, BOTTOM, 712 - BOTTOM, EDGE);
        if self.details
            && let Some(s) = current
        {
            self.analysis(c, s);
            return;
        }
        for (x, w, t, align) in [
            (710, 79, "Время", 0),
            (791, 127, "Событие", 0),
            (915, 67, "Длит.", DT_RIGHT),
            (982, 78, "Пик", DT_RIGHT),
        ] {
            c.print(x, 433, w, 14, SUB, false, t, align);
        }
        if self.history.events.is_empty() {
            c.rect(SPLIT + 1, ROW, 1080 - SPLIT, 712 - ROW, 0, BG);
            c.text(700, 477, 345, 15, TXT, false, "Событий пока нет");
            c.text(
                700,
                506,
                361,
                14,
                SUB,
                false,
                "Здесь появятся задержки от 300 мс",
            );
            c.text(700, 526, 361, 14, SUB, false, "и периоды высокой нагрузки.");
        }
        for (i, e) in self
            .history
            .events
            .iter()
            .rev()
            .skip(self.page * PAGE)
            .take(PAGE)
            .enumerate()
        {
            if let Some(p) = self.history.find(e.peak) {
                let y = ROW + i as i32 * HEIGHT;
                let active = Some(e.peak) == self.selected;
                if active {
                    c.rect(SPLIT + 1, y, 1080 - SPLIT, HEIGHT - 1, 0, SELECT);
                    c.rect(SPLIT + 1, y, 3, HEIGHT - 1, 0, ACCENT);
                } else if self.hover == Action::Event(self.page * PAGE + i) {
                    c.rect(SPLIT + 1, y, 1080 - SPLIT, HEIGHT - 1, 0, EDGE);
                }
                let fg = if active { ACCENT } else { SUB };
                c.number(688, y + 9, 80, 14, fg, &p.time);
                let (name, color, peak) = match index(e.cause) {
                    Some(k) => (
                        NAMES[k],
                        COLORS[k],
                        format!("{:.0}%", value(p, k).unwrap_or_default()),
                    ),
                    None if e.cause == Cause::Marker => ("Метка", ACCENT, "—".into()),
                    None => ("Задержка", RED, format!("{} мс", p.delay_ms)),
                };
                c.rect(792, y + 12, 8, 8, 1, color);
                c.text(809, y + 8, 110, 15, TXT, false, name);
                let duration = if e.start == e.end {
                    "—".into()
                } else {
                    format!("{} с", (e.end - e.start) / 1000 + 1)
                };
                c.number(907, y + 9, 75, 14, SUB, &duration);
                c.number(
                    983,
                    y + 9,
                    77,
                    14,
                    if e.cause == Cause::Delay { RED } else { TXT },
                    &peak,
                );
            }
        }
    }

    fn analysis(&self, c: &mut Canvas, s: &Sample) {
        let a = self.history.analyze(s);
        c.text(699, 433, 115, 14, SUB, false, "Ресурс");
        for (x, w, label) in [
            (813, 78, "До¹"),
            (895, 80, "В момент"),
            (981, 79, "Δ, п. п."),
        ] {
            c.print(x, 433, w, 14, SUB, false, label, DT_RIGHT);
        }
        c.rule(SPLIT, 455, 400, EDGE);
        for (i, key) in KEYS.iter().enumerate() {
            let y = ROW + i as i32 * HEIGHT;
            let now = value(s, i);
            let before = a.before[i];
            let diff = now.zip(before).map(|(x, b)| x - b);
            let active = Some(*key) == a.focus;
            if active {
                c.rect(SPLIT + 1, y, 399, HEIGHT - 1, 0, SELECT);
            }
            c.rect(699, y + 12, 8, 8, 1, COLORS[i]);
            c.text(717, y + 8, 100, 15, TXT, false, NAMES[i]);
            c.number(813, y + 9, 78, 15, SUB, &pct(before));
            c.number(895, y + 9, 80, 15, TXT, &pct(now));
            let change = diff.map_or_else(
                || "—".into(),
                |d| {
                    if d.abs() < 0.05 {
                        "0.0".into()
                    } else {
                        format!("{d:+.1}")
                    }
                },
            );
            c.number(
                981,
                y + 9,
                79,
                15,
                if active { ACCENT } else { SUB },
                &change,
            );
            c.rule(SPLIT + 1, y + HEIGHT - 1, 399, GRID);
        }
        c.text(
            699,
            593,
            366,
            14,
            MUTED,
            false,
            "¹ Среднее за 10 с до события или замера.",
        );
        let (title, line1, line2) = match a.focus {
            Some(Cause::Cpu) => (
                "Высокая нагрузка на CPU",
                "Проверьте лидеров в столбце CPU. Поставьте",
                "фоновые задачи на паузу и повторите тест.",
            ),
            Some(Cause::Gpu) => (
                "Видеокарта под нагрузкой",
                "Попробуйте ограничить FPS или снизить",
                "качество теней. Сравните тот же участок игры.",
            ),
            Some(Cause::Ram) => (
                "Мало свободной памяти",
                "Отсортируйте процессы по ОЗУ. Сохраните",
                "работу и закройте ненужные вкладки.",
            ),
            Some(Cause::Disk) => (
                "Диск почти полностью занят",
                "Приостановите загрузки и синхронизацию.",
                "Учтите, что I/O включает и сетевой обмен.",
            ),
            _ if s.delay_ms >= 300 => (
                "Таймер сработал с опозданием",
                "Видимых перегрузок нет. Проверьте соседние",
                "секунды и время кадра в самой игре.",
            ),
            _ => (
                "Явных всплесков не видно",
                "Посмотрите на секунду или две раньше.",
                "Краткий фриз мог попасть между замерами.",
            ),
        };
        c.text(699, 624, 368, 16, TXT, true, title);
        c.text(699, 651, 368, 15, SUB, false, line1);
        c.text(699, 673, 368, 15, SUB, false, line2);
    }

    fn preferences(&self, c: &mut Canvas) {
        c.line(
            &[(40, 82), (33, 89), (40, 96)],
            2,
            if self.hover == Action::Back {
                ACCENT
            } else {
                TXT
            },
        );
        c.text(53, 80, 130, 17, TXT, true, "К графикам");
        c.rule(0, 120, 1080, EDGE);
        c.text(
            34,
            161,
            620,
            20,
            TXT,
            true,
            "Обновления через GitHub Releases",
        );
        c.text(34,198,722,15,SUB,false,"Проверка при запуске и затем раз в 6 часов. Новая версия вступит в силу после перезапуска.");
        c.text(34, 227, 732, 15, ACCENT, false, &self.status);
        if !self.demo {
            c.rect(793, 166, 18, 18, 2, if self.auto { ACCENT } else { SUB });
            if self.auto {
                c.line(&[(796, 174), (800, 179), (808, 170)], 2, BG)
            } else {
                c.rect(795, 168, 14, 14, 0, BG);
            }
            c.text(821, 167, 220, 15, TXT, false, "Обновлять автоматически");
            c.rect(
                818,
                211,
                214,
                38,
                3,
                if self.hover == Action::Check {
                    EDGE
                } else {
                    PANEL
                },
            );
            c.print(818, 222, 214, 15, TXT, true, "Проверить сейчас", DT_CENTER);
        }
        c.rule(0, 286, 1080, EDGE);
        c.text(34, 311, 720, 17, TXT, true, "Метка фриза");
        c.text(
            193,
            312,
            580,
            15,
            SUB,
            false,
            if self.demo {
                "В деморежиме доступна кнопка «Метка»."
            } else {
                "Отмечает последний замер, даже когда окно скрыто в трее."
            },
        );
        if !self.demo {
            c.rect(793, 311, 18, 18, 2, if self.hotkey { ACCENT } else { SUB });
            if self.hotkey {
                c.line(&[(796, 319), (800, 324), (808, 315)], 2, BG);
            } else {
                c.rect(795, 313, 14, 14, 0, BG);
            }
            c.text(821, 312, 218, 15, TXT, false, "Включить Ctrl+Alt+F8");
        }
        c.rule(0, 355, 1080, EDGE);
        c.text(34, 380, 520, 20, TXT, true, "Как читать показания");
        for (i,(title,detail)) in [
            ("Задержка","Отдельный таймер отмечает опоздания от 300 мс. Это не измерение FPS."),
            ("Пороги","Два замера подряд от 92% CPU, 98% GPU, 94% памяти или 95% диска создают событие."),
            ("Разбор","Сравнивает замер со средним за предыдущие 10 с. Разница указана в процентных пунктах."),
            ("GPU и диск","Показаны самый занятый движок GPU и самый загруженный диск. Прочерк означает отсутствие данных."),
            ("Процессы","I/O включает файлы и сеть. Совпадение пика с задержкой не доказывает её причину."),
            ("Отчёт","За 30 минут сохраняются время, показания, имена процессов и PID. Экспорт создаёт локальный JSON."),
            ("Клавиши","Стрелки перемещают маркер по секундам. Esc возвращает к текущим данным."),
        ].iter().enumerate(){
            let y=433+i as i32*39;
            c.text(35,y,152,15,TXT,true,title);
            c.text(197,y,855,15,SUB,false,detail);
        }
    }
}
