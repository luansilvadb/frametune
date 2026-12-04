//! Vigília: o PC e a tela não dormem durante as sessões
//! (`SetThreadExecutionState`, não persistente: some com o processo e não mexe
//! no plano de energia).

use std::marker::PhantomData;

use windows_sys::Win32::System::Power::{
    ES_CONTINUOUS, ES_DISPLAY_REQUIRED, ES_SYSTEM_REQUIRED, SetThreadExecutionState,
};

/// Enquanto existir, o sistema e a tela ficam acordados. Vale para a thread
/// que a criou (por isso não é `Send`); o `Drop` devolve o normal.
#[derive(Debug)]
pub struct Vigilia {
    ativa: bool,
    _thread: PhantomData<*const ()>,
}

impl Vigilia {
    /// Chame na thread que roda as sessões.
    pub fn iniciar() -> Self {
        // SAFETY: só flags; sem ponteiros.
        let anterior = unsafe {
            SetThreadExecutionState(ES_CONTINUOUS | ES_SYSTEM_REQUIRED | ES_DISPLAY_REQUIRED)
        };
        Self {
            ativa: anterior != 0,
            _thread: PhantomData,
        }
    }

    /// O Windows aceitou o pedido.
    pub fn ativa(&self) -> bool {
        self.ativa
    }
}

impl Drop for Vigilia {
    fn drop(&mut self) {
        // SAFETY: só flags; volta ao normal na mesma thread.
        unsafe { SetThreadExecutionState(ES_CONTINUOUS) };
    }
}
