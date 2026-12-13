//! Leituras do `/proc` do próprio processo.

/// Ticks de CPU (usuário + sistema) do processo; 1 tick = 10 ms (100 Hz).
#[must_use]
pub fn cpu_ticks() -> Option<u64> {
    let stat = std::fs::read_to_string("/proc/self/stat").ok()?;
    // O nome do processo (campo 2) fica entre parênteses e pode ter espaço.
    let rest = stat.rsplit_once(')')?.1;
    let mut fields = rest.split_whitespace().skip(11);
    let user: u64 = fields.next()?.parse().ok()?;
    let system: u64 = fields.next()?.parse().ok()?;
    Some(user + system)
}

/// Memória residente do processo, em MB.
#[must_use]
pub fn rss_mb() -> Option<f64> {
    let status = std::fs::read_to_string("/proc/self/status").ok()?;
    let kb: f64 = status
        .lines()
        .find_map(|l| l.strip_prefix("VmRSS:"))?
        .trim()
        .trim_end_matches("kB")
        .trim()
        .parse()
        .ok()?;
    Some(kb / 1024.0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn le_o_proprio_processo() {
        assert!(cpu_ticks().is_some());
        assert!(rss_mb().is_some_and(|m| m > 0.0));
    }
}
