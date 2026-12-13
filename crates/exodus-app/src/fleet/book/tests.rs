use super::*;

fn host(id: &str, label: &str, endpoints: &[&str]) -> Host {
    Host {
        id: id.into(),
        label: label.into(),
        endpoints: endpoints.iter().map(|e| (*e).to_owned()).collect(),
        ..Host::default()
    }
}

fn remote(id: &str, label: &str, endpoints: &[&str]) -> Remote {
    Remote {
        id: id.into(),
        label: label.into(),
        endpoints: endpoints.iter().map(|e| (*e).to_owned()).collect(),
    }
}

#[test]
fn plano_cria_reendereca_renomeia_e_remove() {
    let now = [
        remote("a", "a", &["a.example.ts.net"]),
        remote("b", "b", &["b.example.ts.net"]),
        remote("c", "c", &["c.example.ts.net"]),
    ];
    let wanted = [
        remote("a", "a", &["a2.example.ts.net"]),
        remote("b", "bee", &["b.example.ts.net"]),
        remote("d", "d", &["d.example.ts.net"]),
    ];
    assert_eq!(
        plan(&now, &wanted),
        [
            Change::Readdress(wanted[0].clone()),
            Change::Rename {
                id: "b".into(),
                label: "bee".into()
            },
            Change::Add(wanted[2].clone()),
            Change::Remove("c".into()),
        ]
    );
    assert!(plan(&wanted, &wanted).is_empty());
}

#[test]
fn a_propria_maquina_nao_vira_remoto() {
    let mut me = host("host:1", "desktop", &["desktop.example.ts.net"]);
    me.host_id = Some("abc".into());
    let other = host("host:2", "vps", &["vps.example.ts.net"]);
    let mut book = HostBook::default();
    book.apply_list(HostList {
        hosts: vec![me, other],
        hash: "h1".into(),
        diagnostics: Vec::new(),
    });
    assert_eq!(book.remotes().len(), 2);
    book.set_local_id(Some("abc".into()));
    assert_eq!(
        book.remotes(),
        [remote("host:2", "vps", &["vps.example.ts.net"])]
    );
}

#[test]
fn hash_igual_nao_relista_e_payload_estranho_relista() {
    let mut book = HostBook::default();
    assert!(!book.apply_list(HostList {
        hash: "h1".into(),
        ..HostList::default()
    }));
    assert!(!book.needs_list(&json!({"hash": "h1"})));
    assert!(book.needs_list(&json!({"hash": "h2"})));
    assert!(book.needs_list(&json!(null)));
}

#[test]
fn fim_da_edicao_aplica_lista_relida_e_resultado() {
    let mut book = HostBook::default();
    let put = PutResult {
        host: host("host:9", "lab", &["lab.example.ts.net"]),
        hash: "h3".into(),
    };
    let done = EditDone {
        relisted: Some(HostList {
            hosts: vec![host("host:1", "vps", &["vps.example.ts.net"])],
            hash: "h2".into(),
            diagnostics: Vec::new(),
        }),
        result: Ok(Applied::Put(Box::new(put))),
    };
    book.finish(done).unwrap();
    assert_eq!(book.sync().hosts().len(), 2);
    assert_eq!(book.cache().hash, None, "hash some até o próximo list");
    let err = EditDone {
        relisted: None,
        result: Err("x".into()),
    };
    assert_eq!(book.finish(err), Err("x".into()));
}

#[test]
fn erros_de_validacao_traduzidos() {
    let e = HostError::InvalidLabel("empty");
    assert_eq!(edit_text(&e), "nome inválido (vazio)");
    let e = HostError::LabelTaken {
        label: "a".into(),
        by: "b".into(),
    };
    assert_eq!(edit_text(&e), "já existe um host com esse nome");
}
