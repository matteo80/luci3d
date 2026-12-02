//! Annulla / Ripeti: copie del progetto prima di ogni modifica.
//!
//! A fine fotogramma, se il progetto è cambiato e non c'è un trascinamento o una scrittura in corso,
//! lo stato precedente va nella pila di Annulla. Così ogni gesto (un fader trascinato, un nome scritto,
//! un richiamo spostato) è un solo passo, senza dover segnalare ogni modifica a mano.

use crate::model::Project;

const MAX_STEPS: usize = 200;

pub struct History {
    undo: Vec<Project>,
    redo: Vec<Project>,
    /// Ultimo stato registrato
    base: Project,
}

impl History {
    pub fn new(p: &Project) -> Self {
        Self { undo: Vec::new(), redo: Vec::new(), base: p.clone() }
    }

    /// Nuovo progetto o progetto aperto: la cronologia riparte da qui
    pub fn reset(&mut self, p: &Project) {
        *self = Self::new(p);
    }

    /// Registra le modifiche fatte dall'ultimo passo
    pub fn commit(&mut self, p: &Project) {
        if *p != self.base {
            let prev = std::mem::replace(&mut self.base, p.clone());
            self.undo.push(prev);
            if self.undo.len() > MAX_STEPS {
                self.undo.remove(0);
            }
            self.redo.clear();
        }
    }

    pub fn can_undo(&self, p: &Project) -> bool {
        !self.undo.is_empty() || *p != self.base
    }

    pub fn can_redo(&self) -> bool {
        !self.redo.is_empty()
    }

    /// Torna allo stato precedente. Falso se non c'è niente da annullare.
    pub fn undo(&mut self, p: &mut Project) -> bool {
        self.commit(p);
        let Some(prev) = self.undo.pop() else { return false };
        self.redo.push(std::mem::replace(p, prev));
        self.base = p.clone();
        true
    }

    pub fn redo(&mut self, p: &mut Project) -> bool {
        self.commit(p);
        let Some(next) = self.redo.pop() else { return false };
        self.undo.push(std::mem::replace(p, next));
        self.base = p.clone();
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn annulla_e_ripeti() {
        let mut p = Project::default();
        let mut h = History::new(&p);
        assert!(!h.can_undo(&p));
        p.title = "A".into();
        h.commit(&p);
        p.title = "B".into();
        h.commit(&p);
        h.commit(&p); // nessuna modifica: nessun passo
        assert!(h.undo(&mut p));
        assert_eq!(p.title, "A");
        assert!(h.undo(&mut p));
        assert_eq!(p.title, "Nuovo brano");
        assert!(!h.undo(&mut p));
        assert!(h.redo(&mut p));
        assert_eq!(p.title, "A");
        // Una modifica nuova cancella i Ripeti
        p.title = "C".into();
        h.commit(&p);
        assert!(!h.can_redo());
        // Modifica non ancora registrata: Annulla la registra e la toglie
        p.title = "D".into();
        assert!(h.undo(&mut p));
        assert_eq!(p.title, "C");
        assert!(h.redo(&mut p));
        assert_eq!(p.title, "D");
    }
}
