//! `ObterMapa`: junta as três camadas para a identidade do pipe. Só leitura,
//! por `&self`: não pega a trava do ciclo, não renova o motor e não repassa
//! nada ao coordenador nem ao atualizador.

use super::*;

use nvt_ipc::{CabecalhoMapa, CamadaMapa, DisponibilidadeMapa, PaginaMapa};

use crate::nucleo::{ParteDriver, QuemPediu, texto_pausa};
use crate::usuario::itens_sem_sessao;

impl<S: DriverStore> Atendimento<'_, '_, S> {
    pub(super) fn mapa(
        &self,
        identidade: &IdentidadeCliente,
        inicio: u32,
        agora: Instant,
    ) -> Resposta {
        let driver = self.nucleo.mapa(&self.integracao.quem_pediu(identidade));
        self.integracao.mapa(identidade, inicio, agora, driver)
    }
}

impl Integracao {
    fn quem_pediu(&self, identidade: &IdentidadeCliente) -> QuemPediu {
        QuemPediu {
            aceites: self
                .usuario
                .as_ref()
                .map(|u| u.aceites_drs(Some(&identidade.sid)))
                .unwrap_or_default(),
            console: self
                .console
                .as_ref()
                .is_some_and(|c| c.sid == identidade.sid),
        }
    }

    pub(crate) fn mapa(
        &self,
        identidade: &IdentidadeCliente,
        inicio: u32,
        agora: Instant,
        driver: ParteDriver,
    ) -> Resposta {
        let mut itens = driver.itens;
        let pausa = driver.estado.motivo_pausa.map(texto_pausa);
        let (usuario, sem_sessao) = match &self.usuario {
            Some(u) => u.mapa(identidade, pausa, agora),
            None => {
                let motivo = if driver.somente_leitura {
                    "o serviço está em modo somente leitura e não fala com o agente"
                } else {
                    "o serviço não conseguiu abrir os dados das contas"
                };
                (itens_sem_sessao(motivo), Some(motivo.to_owned()))
            }
        };
        itens.extend(usuario);
        itens.sort_by(|a, b| {
            (a.camada, &a.regra, &a.nome_alvo, &a.alvo, &a.setting).cmp(&(
                b.camada,
                &b.regra,
                &b.nome_alvo,
                &b.alvo,
                &b.setting,
            ))
        });

        let mut estado = driver.estado;
        estado.atualizacao = self.estado_atualizacao();
        let mut resposta = Resposta::Estado(estado);
        let mut maquina = self.saude_maquina();
        let mut limpeza: Vec<_> = maquina.limpeza.take().into_iter().collect();
        if let Some(u) = &self.usuario {
            u.projetar(identidade, &mut resposta, 0, agora);
            if let Resposta::Saude(s) = u.obter_saude(identidade, &maquina, agora) {
                limpeza.extend(s.limpeza);
            }
        }
        let Resposta::Estado(estado) = resposta else {
            unreachable!("projetar mantém o tipo da resposta");
        };
        let camada = |camada, motivo: &Option<String>| DisponibilidadeMapa {
            camada,
            motivo: motivo.clone(),
        };
        let cabecalho = CabecalhoMapa {
            estado,
            gerado_unix: agora_unix(),
            driver_lido_unix: driver.lido_unix,
            varredura_unix: driver.varredura_unix,
            somente_leitura: driver.somente_leitura,
            camadas: vec![
                camada(CamadaMapa::Driver, &driver.indisponivel),
                camada(CamadaMapa::Windows, &sem_sessao),
                camada(CamadaMapa::ArquivoJogo, &sem_sessao),
            ],
            modo_limpeza: nvt_manutencao::MODO_LIMPEZA,
            limpeza,
            partidas: cfg!(feature = "medicao-partidas"),
            omitidos: 0,
        };
        Resposta::Mapa(Box::new(PaginaMapa::montar(cabecalho, itens, inicio)))
    }
}
