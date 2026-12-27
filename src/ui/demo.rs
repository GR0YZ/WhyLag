use crate::history::{History, Process, Sample};

pub fn fill(h: &mut History) {
    for t in 0..300u64 {
        let spike = (122..129).contains(&t) || (243..248).contains(&t);
        let wave = |n: f64| (t as f64 * n).sin();
        let cpu = if spike {
            96. + wave(1.) * 3.
        } else {
            29. + wave(0.17) * 10. + wave(0.77) * 5. + wave(2.1) * 6.
        };
        let gpu = 61. + wave(0.11) * 12. + wave(0.6) * 6. + wave(1.33) * 4.;
        let disk = if (189..197).contains(&t) {
            99.
        } else {
            8. + wave(0.8) * 5. + wave(1.87) * 2.
        };
        let mut s = Sample {
            timestamp_ms: (t + 1) * 1000,
            time: format!("19:{:02}:{:02}", 40 + t / 60, t % 60),
            cpu,
            ram: 44. + wave(0.04) * 2. + t as f64 / 60.,
            gpu: Some(gpu),
            disk: Some(disk),
            delay_ms: if t == 269 { 471 } else { 4 },
            processes: vec![],
        };
        for (i, name) in [
            "Game.exe",
            "browser.exe",
            "System",
            "editor.exe",
            "chat.exe",
            "explorer.exe",
            "SearchHost.exe",
            "audiodg.exe",
        ]
        .iter()
        .enumerate()
        {
            s.processes.push(Process {
                name: name.to_string(),
                pid: 2316 + 436 * i as u32,
                cpu: cpu * [0.6, 0.16, 0.08, 0.05, 0.03, 0.023, 0.014, 0.007][i],
                ram_mib: [4540, 1208, 142, 694, 305, 153, 85, 32][i],
                gpu: Some(gpu * [0.8, 0.1, 0.03, 0.02, 0.01, 0.004, 0.0, 0.0][i]),
                io_mib_s: disk * [0.4, 0.1, 1.9, 0.2, 0.02, 0.01, 0.0, 0.0][i],
            });
        }
        h.push(s);
    }
}
