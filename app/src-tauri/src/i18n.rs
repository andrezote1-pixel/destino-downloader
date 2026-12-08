//! Texts the shell shows itself (tray menu, tray tooltip, notifications), in the language the
//! UI uses. The main window reports its language (`set_ui_language`), which already resolves
//! "same as the system" the way the rest of the UI does.

use std::sync::RwLock;

static LANGUAGE: RwLock<String> = RwLock::new(String::new());

/// Remembers the UI language; returns whether it changed.
pub fn set_language(code: &str) -> bool {
    let mut lang = LANGUAGE.write().unwrap_or_else(|e| e.into_inner());
    if *lang == code {
        return false;
    }
    *lang = code.to_string();
    true
}

/// `key` (the English text) in the UI language, with `{name}` placeholders filled in.
pub fn tr(key: &str, vars: &[(&str, &str)]) -> String {
    let lang = LANGUAGE.read().unwrap_or_else(|e| e.into_inner()).clone();
    let mut text = lookup(&lang, key).unwrap_or(key).to_string();
    for (name, value) in vars {
        text = text.replace(&format!("{{{name}}}"), value);
    }
    text
}

fn lookup(_lang: &str, key: &str) -> Option<&'static str> {
    // Destino Downloader: sempre português do Brasil, qualquer que seja o idioma informado.
    let row = TEXTS.iter().find(|row| row[0] == key)?;
    Some(row[1])
}

/// Inglês (chave) e português do Brasil — o Destino Downloader fala só PT-BR.
const TEXTS: &[[&str; 2]] = &[
    ["Open Prism", "Abrir Destino Downloader"],
    ["Add URL…", "Adicionar URL…"],
    ["Pause all", "Pausar tudo"],
    ["Resume all", "Retomar tudo"],
    ["Speed limiter", "Limitador de velocidade"],
    ["Mini window", "Minijanela"],
    ["Drop zone", "Área de soltar"],
    ["Hide tray icon", "Ocultar ícone da bandeja"],
    ["Hide menu bar icon", "Ocultar ícone da barra de menus"],
    ["Quit Prism", "Sair do Destino Downloader"],
    ["Prism — idle", "Destino Downloader — ocioso"],
    [
        "Prism — {count} downloading · {speed}",
        "Destino Downloader — {count} baixando · {speed}",
    ],
    ["Download added", "Download adicionado"],
    ["Download complete", "Download concluído"],
    ["Download failed", "Falha no download"],
    ["Queue finished", "Fila concluída"],
    [
        "{name} has no more downloads.",
        "A fila {name} não tem mais downloads.",
    ],
    ["Added to the list", "Adicionado à lista"],
    ["Downloading in the browser", "Baixando no navegador"],
    [
        "{host} lets only a web browser download this file, so the browser is downloading it.",
        "{host} só permite baixar este arquivo pelo navegador, então ele está sendo baixado por lá.",
    ],
    ["Conversion finished", "Conversão concluída"],
    ["Smaller file ready", "Arquivo reduzido pronto"],
    ["ZIP file ready", "Arquivo ZIP pronto"],
    ["Conversion failed", "Falha na conversão"],
];

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_row_keeps_the_placeholders() {
        let names = |s: &str| {
            let mut v: Vec<String> = s
                .split('{')
                .skip(1)
                .filter_map(|p| p.split_once('}').map(|(n, _)| n.to_string()))
                .collect();
            v.sort();
            v
        };
        for row in TEXTS {
            for text in &row[1..] {
                assert_eq!(names(text), names(row[0]), "{text}");
                assert!(!text.trim().is_empty());
            }
        }
    }

    #[test]
    fn always_brazilian_portuguese() {
        for lang in ["", "en", "cs", "pt"] {
            set_language(lang);
            assert_eq!(tr("Pause all", &[]), "Pausar tudo");
            assert_eq!(
                tr("{name} has no more downloads.", &[("name", "Noite")]),
                "A fila Noite não tem mais downloads."
            );
        }
        assert_eq!(tr("Open Prism", &[]), "Abrir Destino Downloader");
        assert_eq!(tr("Something new", &[]), "Something new");
    }
}
