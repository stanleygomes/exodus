//! Medidas do M4 dentro do app: tempo de pintura por quadro e a latência
//! tecla → eco aplicado → eco pintado. Desligada, cada gancho é um `if`.

use std::time::{Duration, Instant, SystemTime};

/// Tecla enviada que ainda espera o eco.
#[derive(Debug, Clone, Copy)]
struct Pending {
    sent: Instant,
    applied: bool,
}

/// O que foi coletado desde o último [`Probe::take`].
#[derive(Debug, Default, Clone)]
pub struct Samples {
    /// Tempo de pintura de cada quadro (prepaint + paint, CPU).
    pub paint: Vec<Duration>,
    /// Parte do quadro gasta em moldar as linhas sujas (prepaint).
    pub shape: Vec<Duration>,
    /// Tecla enviada → lote com o eco aplicado no `Term`.
    pub key_applied: Vec<Duration>,
    /// Tecla enviada → fim da pintura do primeiro quadro com o eco.
    pub key_painted: Vec<Duration>,
}

/// Coletor ligado só no modo `EXODUS_BENCH`.
#[derive(Debug, Default)]
pub struct Probe {
    on: bool,
    samples: Samples,
    pending: Option<Pending>,
    paints: u64,
    first_live: Option<SystemTime>,
}

impl Probe {
    /// Liga a coleta.
    pub const fn enable(&mut self) {
        self.on = true;
    }

    /// Chamado ao enviar uma tecla.
    pub fn key_sent(&mut self) {
        if self.on {
            self.pending = Some(Pending {
                sent: Instant::now(),
                applied: false,
            });
        }
    }

    /// Chamado ao fim de cada lote aplicado ao `Term`.
    pub fn batch_applied(&mut self) {
        if let Some(p) = self.pending.as_mut()
            && !p.applied
        {
            p.applied = true;
            self.samples.key_applied.push(p.sent.elapsed());
        }
    }

    /// Chamado ao fim de cada pintura. `live` = já recebeu o snapshot.
    pub fn frame_painted(&mut self, paint: Duration, shape: Duration, live: bool) {
        if !self.on {
            return;
        }
        self.paints += 1;
        self.samples.paint.push(paint);
        self.samples.shape.push(shape);
        if live && self.first_live.is_none() {
            self.first_live = Some(SystemTime::now());
        }
        if let Some(p) = self.pending
            && p.applied
        {
            self.samples.key_painted.push(p.sent.elapsed());
            self.pending = None;
        }
    }

    /// Entrega e zera as amostras.
    pub fn take(&mut self) -> Samples {
        std::mem::take(&mut self.samples)
    }

    /// Quadros pintados desde que a coleta ligou.
    #[must_use]
    pub const fn paints(&self) -> u64 {
        self.paints
    }

    /// Instante do primeiro quadro pintado com o terminal no ar.
    #[must_use]
    pub const fn first_live(&self) -> Option<SystemTime> {
        self.first_live
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn eco_so_conta_depois_do_lote_aplicado() {
        let mut p = Probe::default();
        p.enable();
        p.key_sent();
        // Quadro disparado pelo próprio envio: ainda sem eco.
        p.frame_painted(Duration::from_millis(1), Duration::ZERO, true);
        assert!(p.samples.key_painted.is_empty());
        p.batch_applied();
        p.frame_painted(Duration::from_millis(1), Duration::ZERO, true);
        let s = p.take();
        assert_eq!((s.key_applied.len(), s.key_painted.len()), (1, 1));
        assert_eq!(s.paint.len(), 2);
        assert!(p.first_live().is_some());
    }

    #[test]
    fn desligada_nao_coleta() {
        let mut p = Probe::default();
        p.key_sent();
        p.batch_applied();
        p.frame_painted(Duration::from_millis(1), Duration::ZERO, true);
        assert_eq!(p.paints(), 0);
        assert!(p.take().paint.is_empty());
    }
}
