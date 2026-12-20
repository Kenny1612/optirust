//! Pages de l'interface (une méthode `page_*` par entrée de la barre latérale).
use super::*;

// ---------- Pages ----------

impl App {
    pub(crate) fn page_home(&mut self, ui: &mut Ui, act: &mut Option<Act>) {
        let p = pal();
        if self.drives.is_none() {
            self.drives = Some(vec![]);
            self.bg(|| Msg::Drives(disk::drives()));
        }
        let (ok, total) = self.applied();
        let overlay_on = self.overlay_running();
        // Réglages remis à leur valeur d'origine par Windows (souvent après une mise à jour).
        let saved: Vec<String> = backup_ids(&self.backup).into_iter().map(|x| x.0).collect();
        let reverted: Vec<String> = self.rows.iter().filter(|r| r.supported && r.ok < r.n && saved.contains(&r.id)).map(|r| r.id.clone()).collect();
        if !reverted.is_empty() {
            card_with(ui, 18.0, 14, |ui| {
                ui.horizontal(|ui| {
                    ui.label(RichText::new("⚠").size(20.0).color(p.orange));
                    ui.vertical(|ui| {
                        ui.label(bold(format!("{} réglage(s) ont été annulés par Windows", reverted.len()), 14.5));
                        ui.label(muted(format!("Souvent après une mise à jour. Concernés: {}", reverted.join(", "))));
                    });
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if pill(ui, "Réappliquer", Kind::Primary).clicked() {
                            *act = Some(Act::Apply(reverted.clone()));
                        }
                    });
                });
            });
            ui.add_space(8.0);
        }
        ui.columns(4, |c| {
            if tile(&mut c[0], "⚡", Color32::from_rgb(0x00, 0x7A, 0xFF), "Optimiser", &format!("Profil {}", PROFILE_NAMES[self.profile])) {
                *act = Some(self.confirm_profile());
            }
            let sub = self.estimate.map_or("Temporaires et caches".into(), |e| format!("{:.0} Mo à libérer", e as f64 / 1e6));
            if tile(&mut c[1], "🗑", Color32::from_rgb(0x30, 0xB0, 0xC7), "Nettoyer", &sub) {
                self.page = Page::Clean;
                *act = Some(Act::Estimate);
            }
            if tile(&mut c[2], "🌐", Color32::from_rgb(0x58, 0x56, 0xD6), "Tester le DNS", "Trouver le plus rapide") {
                self.page = Page::Network;
                *act = Some(Act::DnsTest);
            }
            let sub = if overlay_on { format!("Actif · {}", self.ocfg.hotkey) } else { "Désactivé".into() };
            if tile(&mut c[3], "📊", Color32::from_rgb(0xAF, 0x52, 0xDE), "Overlay", &sub) {
                *act = Some(Act::Overlay(!overlay_on));
            }
        });
        ui.add_space(8.0);
        ui.columns(2, |cols| {
            card(&mut cols[0], |ui| {
                ui.label(bold("Ce PC", 17.0));
                ui.add_space(6.0);
                let i = self.info.as_ref();
                let f = |s: Option<String>| s.unwrap_or("…".into());
                for (k, v) in [
                    ("Système", f(i.map(|i| i.os.clone()))),
                    ("Processeur", f(i.map(|i| i.cpu.clone()))),
                    ("Carte graphique", f(i.map(|i| i.gpu.clone()))),
                    ("Mémoire", f(i.map(|i| format!("{:.0} Go", i.ram_gb)))),
                    ("Alimentation", f(i.map(|i| i.plan.clone()))),
                ] {
                    ui.horizontal(|ui| {
                        fixed(ui, 118.0, muted(k));
                        ui.label(RichText::new(v).size(13.5));
                    });
                }
            });
            card(&mut cols[1], |ui| {
                // Score: 70 points pour les réglages appliqués, 30 pour l'espace libre du disque système (20 % libre = plein).
                let tweaks = if total > 0 { ok as f32 / total as f32 } else { 0.0 };
                let sys_drive = self.drives.as_deref().unwrap_or_default().iter().find(|d| d.root.starts_with("C:")).or(self.drives.as_ref().and_then(|d| d.first()));
                let free = sys_drive.map(|d| d.free as f32 / d.total.max(1) as f32);
                let score = tweaks * 70.0 + free.map_or(15.0, |f| (f / 0.2).min(1.0) * 30.0);
                ui.horizontal(|ui| {
                    score_3d(ui, score, 190.0);
                    ui.add_space(6.0);
                    ui.vertical(|ui| {
                        ui.add_space(26.0);
                        ui.label(bold("Score du PC", 17.0));
                        let shown = count_up(ui, "ok", ok as f32, 1.0);
                        ui.label(muted(format!("{shown:.0} sur {total} réglages appliqués")));
                        if let Some(f) = free {
                            ui.label(muted(format!("{:.0} % libre sur le disque système", f * 100.0)));
                        }
                        ui.label(muted(format!("{} élément(s) sauvegardé(s)", backup_ids(&self.backup).len())));
                    });
                });
            });
        });

        section(ui, "Optimiser en un clic");
        card(ui, |ui| {
            segmented(ui, "profil", &mut self.profile, &PROFILE_NAMES, 132.0);
            ui.add_space(4.0);
            let (pname, _, _, desc) = tweaks::PROFILES[self.profile];
            ui.label(muted(format!("{} — {} réglages.", capitalize(desc), self.profile_count(pname))));
            ui.add_space(4.0);
            separator(ui);
            row(
                ui,
                "Créer un point de restauration Windows avant",
                |ui| {
                    ui.label(muted("Recommandé. Permet de tout annuler depuis Windows en cas de souci."));
                },
                |ui| {
                    if toggle(ui, self.restore_point).clicked() {
                        self.restore_point = !self.restore_point;
                    }
                },
            );
            separator(ui);
            ui.add_space(6.0);
            ui.horizontal(|ui| {
                if pill(ui, "Optimiser", Kind::Primary).clicked() {
                    *act = Some(self.confirm_profile());
                }
                if pill(ui, "Tout restaurer", Kind::Glass).clicked() {
                    *act = Some(confirm_restore_all());
                }
            });
        });

        section(ui, "Avant / après (au repos)");
        card(ui, |ui| {
            let b = self.before.as_ref().map(|x| x.1);
            let now = self.now;
            ui.columns(3, |cols| {
                metric(&mut cols[0], "Processus", b.map(|m| m.processes as f64), now.map(|m| m.processes as f64), "", 0);
                metric(&mut cols[1], "Charge CPU", b.map(|m| m.cpu_pct as f64), now.map(|m| m.cpu_pct as f64), " %", 1);
                metric(&mut cols[2], "RAM utilisée", b.map(|m| m.ram_used_gb), now.map(|m| m.ram_used_gb), " Go", 1);
            });
            ui.add_space(6.0);
            ui.horizontal(|ui| {
                ui.label(muted(match &self.before {
                    Some((d, _)) => format!("« Avant » mesuré le {d}, juste avant la première optimisation."),
                    None => "La mesure « avant » sera prise automatiquement à la première optimisation.".into(),
                }));
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if pill(ui, "Mesurer", Kind::Glass).clicked() {
                        *act = Some(Act::Measure);
                    }
                });
            });
        });
    }

    /// Catégories dans l'ordre du catalogue.
    pub(crate) fn tweak_cats(&self) -> Vec<&'static str> {
        let mut cats: Vec<&'static str> = vec![];
        for r in &self.rows {
            let c = tweaks::category(&r.id);
            if !cats.contains(&c) {
                cats.push(c);
            }
        }
        cats
    }

    /// Onglets de la page Optimisations: « Tout », puis chaque catégorie avec réglages actifs / total.
    pub(crate) fn tweak_tabs(&self) -> Vec<String> {
        let count = |c: Option<&str>| {
            let rows = self.rows.iter().filter(|r| c.is_none_or(|c| tweaks::category(&r.id) == c));
            let (on, n) = rows.fold((0, 0), |(on, n), r| (on + (r.ok > 0) as usize, n + 1));
            format!("{on}/{n}")
        };
        let mut v = vec![format!("Tout  {}", count(None))];
        v.extend(self.tweak_cats().into_iter().map(|c| format!("{c}  {}", count(Some(c)))));
        v
    }

    /// Optimisations: colonne de catégories à gauche, réglages à droite.
    pub(crate) fn page_tweaks(&mut self, ui: &mut Ui, act: &mut Option<Act>) {
        let p = pal();
        let tabs = self.tweak_tabs();
        let mut tab = self.sub[Page::Tweaks as usize].min(tabs.len() - 1);
        ui.horizontal_top(|ui| {
            ui.vertical(|ui| {
                ui.set_width(210.0);
                card_with(ui, 14.0, 6, |ui| {
                    ui.spacing_mut().item_spacing.y = 1.0;
                    for (i, t) in tabs.iter().enumerate() {
                        let (label, count) = t.split_once("  ").unwrap_or((t, ""));
                        let sel = tab == i && self.search.is_empty();
                        let (r, resp) = ui.allocate_exact_size(vec2(ui.available_width(), 32.0), Sense::click());
                        if sel {
                            ui.painter().rect_filled(r, 8.0, p.accent);
                        } else if resp.hovered() {
                            ui.painter().rect_filled(r, 8.0, p.fill);
                        }
                        focus_ring(ui, &resp, r, 8.0);
                        let c = if sel { Color32::WHITE } else { p.text };
                        let font = if sel { FontId::new(13.0, FontFamily::Name("bold".into())) } else { FontId::proportional(13.0) };
                        ui.painter().text(r.left_center() + vec2(10.0, 0.0), Align2::LEFT_CENTER, label, font, c);
                        ui.painter().text(r.right_center() - vec2(10.0, 0.0), Align2::RIGHT_CENTER, count, FontId::proportional(12.5), if sel { c } else { p.text2 });
                        if resp.on_hover_cursor(CursorIcon::PointingHand).clicked() {
                            tab = i;
                            self.search.clear();
                        }
                    }
                });
            });
            ui.add_space(8.0);
            ui.vertical(|ui| {
                ui.set_max_width(ui.available_width() - 10.0); // marge pour la barre de défilement
                self.tweak_list(ui, act, tab)
            });
        });
        self.sub[Page::Tweaks as usize] = tab;
    }

    pub(crate) fn tweak_list(&mut self, ui: &mut Ui, act: &mut Option<Act>, tab: usize) {
        let p = pal();
        const FILTERS: [(Filter, &str); 6] = [
            (Filter::All, "Tous"),
            (Filter::On, "Actifs"),
            (Filter::Off, "Inactifs"),
            (Filter::Safe, "● Sûrs"),
            (Filter::Advanced, "▲ Avancés"),
            (Filter::Risky, "◆ Risqués"),
        ];
        let mut f = FILTERS.iter().position(|x| x.0 == self.filter).unwrap_or(0);
        let labels: Vec<String> = FILTERS.iter().map(|x| x.1.to_string()).collect();
        if tabbar(ui, Id::unique("tweak_filter"), &mut f, &labels) {
            self.filter = FILTERS[f].0;
        }
        let q = self.search.to_lowercase();
        let filter = self.filter;
        let keep = |r: &Row| {
            (q.is_empty() || r.name.to_lowercase().contains(&q) || r.id.to_lowercase().contains(&q))
                && match filter {
                    Filter::All => true,
                    Filter::On => r.ok > 0,
                    Filter::Off => r.ok == 0,
                    Filter::Safe => r.risk == 1,
                    Filter::Advanced => r.risk == 2,
                    Filter::Risky => r.risk >= 3,
                }
        };
        let mut cats = self.tweak_cats();
        if q.is_empty() && tab > 0 && tab <= cats.len() {
            cats = vec![cats[tab - 1]];
        }
        let mut shown = 0;
        for cat in cats {
            let rows: Vec<&Row> = self.rows.iter().filter(|r| tweaks::category(&r.id) == cat && keep(r)).collect();
            if rows.is_empty() {
                continue;
            }
            shown += rows.len();
            ui.add_space(14.0);
            ui.horizontal(|ui| {
                ui.label(bold(cat, 15.0));
                let off: Vec<String> = rows.iter().filter(|r| r.supported && r.ok < r.n && (1..3).contains(&r.risk)).map(|r| r.id.clone()).collect();
                if !off.is_empty() {
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        let l = ui
                            .add(egui::Label::new(RichText::new("Tout activer").size(12.5).color(p.accent)).sense(Sense::click()))
                            .on_hover_cursor(CursorIcon::PointingHand)
                            .on_hover_text("Active les réglages sûrs et avancés de cette catégorie (pas les risqués).");
                        if l.clicked() {
                            *act = Some(Act::Apply(off));
                        }
                    });
                }
            });
            card(ui, |ui| {
                for (i, r) in rows.iter().enumerate() {
                    if i > 0 {
                        separator(ui);
                    }
                    let on = r.ok > 0;
                    let resp = row(
                        ui,
                        &r.name,
                        |ui| {
                            ui.label(muted(&r.id));
                            risk_badge(ui, r.risk);
                            if !r.supported {
                                ui.label(muted("non pris en charge par cette version de Windows"));
                            } else if on && r.ok < r.n {
                                ui.label(RichText::new(format!("partiel ({}/{})", r.ok, r.n)).size(12.0).color(p.orange));
                            }
                        },
                        |ui| {
                            ui.add_enabled_ui(r.supported, |ui| {
                                if toggle(ui, on).clicked() {
                                    let ids = vec![r.id.clone()];
                                    *act = Some(if on {
                                        Act::Restore(ids)
                                    } else if r.risk >= 3 {
                                        Act::Confirm(Confirm {
                                            title: "Réglage risqué".into(),
                                            body: format!(
                                                "« {} »\n\nCe réglage peut réduire la sécurité ou poser problème sur certains matériels. Continuer ?",
                                                r.name
                                            ),
                                            danger: true,
                                            then: Box::new(Act::Apply(ids)),
                                        })
                                    } else {
                                        Act::Apply(ids)
                                    });
                                }
                            });
                        },
                    );
                    resp.on_hover_text(RichText::new(&r.detail).monospace().size(11.5));
                }
            });
        }
        if shown == 0 {
            ui.add_space(30.0);
            ui.vertical_centered(|ui| ui.label(muted("Aucun réglage ne correspond.")));
        }
    }

    pub(crate) fn page_games(&mut self, ui: &mut Ui, act: &mut Option<Act>) {
        let tab = self.sub[Page::Games as usize];
        if tab == 2 {
        let state = self.nvidia.clone();
        card(ui, |ui| {
            row(
                ui,
                "Carte graphique NVIDIA: latence faible et performances max",
                |ui| {
                    ui.label(muted(match &state {
                        None => "Vérification…".to_string(),
                        Some(Ok(_)) => "Profil global du pilote. Désactiver remet les valeurs par défaut du pilote.".to_string(),
                        Some(Err(e)) => format!("Indisponible: {e}. Cartes AMD et Intel: non prises en charge."),
                    }));
                },
                |ui| {
                    let on = matches!(state, Some(Ok(true)));
                    ui.add_enabled_ui(matches!(state, Some(Ok(_))), |ui| {
                        if toggle(ui, on).clicked() {
                            *act = Some(Act::Nvidia(!on));
                        }
                    });
                },
            );
        });
        }
        if tab == 0 {
        card(ui, |ui| {
            ui.horizontal(|ui| {
                ui.vertical(|ui| {
                    ui.label(bold("Steam et Epic Games", 16.0));
                    ui.label(muted("Les jeux installés sont détectés automatiquement."));
                });
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if pill(ui, "Détecter les jeux", Kind::Primary).clicked() {
                        *act = Some(Act::Detect);
                    }
                });
            });
        });
        let ids: Vec<String> = backup_ids(&self.backup).into_iter().map(|x| x.0).collect();
        if let Some(games) = &self.games {
            section(ui, &format!("{} jeu(x) trouvé(s)", games.len()));
            card(ui, |ui| {
                if games.is_empty() {
                    ui.label(muted("Aucun jeu Steam ou Epic trouvé. Ajoutez un jeu manuellement ci-dessous."));
                }
                for (i, (name, exe)) in games.iter().enumerate() {
                    if i > 0 {
                        separator(ui);
                    }
                    let id = game_id(exe);
                    let on = ids.contains(&id);
                    row(
                        ui,
                        name,
                        |ui| {
                            ui.label(muted(exe));
                        },
                        |ui| {
                            if toggle(ui, on).clicked() {
                                *act = Some(if on { Act::Restore(vec![id]) } else { Act::Game(exe.clone()) });
                            }
                            if pill(ui, "▶ Jouer", Kind::Primary).on_hover_text("Libère la mémoire, lance le jeu et lui donne la priorité haute").clicked() {
                                *act = Some(Act::Launch(name.clone(), exe.clone()));
                            }
                        },
                    );
                }
            });
        }
        let done: Vec<&String> = ids.iter().filter(|i| i.starts_with("JEU-")).collect();
        if !done.is_empty() {
            section(ui, "Jeux optimisés");
            card(ui, |ui| {
                for (i, id) in done.iter().enumerate() {
                    if i > 0 {
                        separator(ui);
                    }
                    row(
                        ui,
                        id.trim_start_matches("JEU-"),
                        |ui| {
                            ui.label(muted("Priorité haute · GPU performance"));
                        },
                        |ui| {
                            if pill(ui, "Retirer", Kind::Glass).clicked() {
                                *act = Some(Act::Restore(vec![id.to_string()]));
                            }
                        },
                    );
                }
            });
        }
        section(ui, "Ajouter un jeu manuellement");
        card(ui, |ui| {
            ui.horizontal(|ui| {
                ui.add(
                    egui::TextEdit::singleline(&mut self.custom_exe)
                        .hint_text(r"C:\Jeux\MonJeu\MonJeu.exe")
                        .desired_width(ui.available_width() - 120.0)
                        .margin(vec2(12.0, 8.0)),
                );
                let path = self.custom_exe.trim().trim_matches('"').to_string();
                let valid = path.to_lowercase().ends_with(".exe") && path.contains('\\');
                if ui.add_enabled_ui(valid, |ui| pill(ui, "Ajouter", Kind::Primary)).inner.clicked() {
                    *act = Some(Act::Game(path));
                    self.custom_exe.clear();
                }
            });
            ui.label(muted("Astuce: clic droit sur le raccourci du jeu > Ouvrir l'emplacement du fichier, puis copiez le chemin de l'exe."));
        });
        }

        if tab == 1 {
        section(ui, "Mode jeu automatique");
        let p = pal();
        let running = self.overlay_running();
        card(ui, |ui| {
            row(
                ui,
                "Activer le mode jeu",
                |ui| {
                    ui.label(muted("Pendant le jeu: plan Performances élevées et applications fermées. Tout revient à la fermeture du jeu."));
                },
                |ui| {
                    if toggle(ui, self.ocfg.game_mode).clicked() {
                        self.ocfg.game_mode = !self.ocfg.game_mode;
                        if self.ocfg.game_mode && !running {
                            *act = Some(Act::Overlay(true)); // le mode jeu tourne dans la tâche de fond
                        }
                    }
                },
            );
            for (title, sub, v) in [
                ("Priorité haute pour le jeu", "Le processeur sert le jeu en premier (seulement pendant la partie).", &mut self.ocfg.boost),
                (
                    "Libérer la mémoire en attente",
                    "Si la mémoire libre passe sous 1 Go: vide le cache « en attente » de Windows (contre les saccades).",
                    &mut self.ocfg.purge_standby,
                ),
            ] {
                separator(ui);
                row(
                    ui,
                    title,
                    |ui| {
                        ui.label(muted(sub));
                    },
                    |ui| {
                        if toggle(ui, *v).clicked() {
                            *v = !*v;
                        }
                    },
                );
            }
            separator(ui);
            ui.add_space(4.0);
            ui.label("Applications à fermer pendant le jeu");
            ui.label(muted("Relancées automatiquement après. Rien n'est fermé si la liste est vide."));
            ui.horizontal_wrapped(|ui| {
                let mut remove = None;
                for (i, a) in self.ocfg.close_apps.iter().enumerate() {
                    if chip(ui, &format!("{a}  ✕"), true) {
                        remove = Some(i);
                    }
                }
                if let Some(i) = remove {
                    self.ocfg.close_apps.remove(i);
                }
                for sug in ["discord.exe", "chrome.exe", "msedge.exe", "onedrive.exe", "ms-teams.exe", "spotify.exe"] {
                    if !self.ocfg.close_apps.iter().any(|a| a == sug) && chip(ui, &format!("+ {sug}"), false) {
                        self.ocfg.close_apps.push(sug.into());
                    }
                }
            });
            ui.horizontal(|ui| {
                ui.add(egui::TextEdit::singleline(&mut self.close_input).hint_text("autre.exe").desired_width(200.0).margin(vec2(12.0, 8.0)));
                let name = self.close_input.trim().to_lowercase();
                let valid = name.ends_with(".exe") && !name.contains(['\\', '/']) && !self.ocfg.close_apps.contains(&name);
                if ui.add_enabled_ui(valid, |ui| pill(ui, "Ajouter", Kind::Glass)).inner.clicked() {
                    self.ocfg.close_apps.push(name);
                    self.close_input.clear();
                }
            });
            separator(ui);
            ui.add_space(4.0);
            let n = self.ocfg.game_exes.len();
            let list = if n == 0 { "aucun: lancez « Détecter les jeux » ci-dessus.".to_string() } else { self.ocfg.game_exes.join(", ") };
            ui.label(muted(format!("Jeux surveillés ({n}): {list}")));
            if self.ocfg.game_mode && !running {
                ui.label(RichText::new("La tâche de fond est arrêtée: le mode jeu ne fonctionnera pas (page Overlay).").size(12.0).color(p.orange));
            }
        });
        }
    }

    pub(crate) fn onboarding(&mut self, ctx: &egui::Context, act: &mut Option<Act>) {
        let usage = self.onboard.as_ref().map_or(0, |o| o.usage);
        let profile = [1, 2, 0][usage.min(2)]; // compétition, streaming, polyvalent
        let count = self.profile_count(tweaks::PROFILES[profile].0);
        let logo = self.logo.id();
        let Some(ob) = &mut self.onboard else { return };
        let mut finish: Option<bool> = None;
        let modal = egui::Modal::new(Id::unique("onboard")).backdrop_color(Color32::from_black_alpha(110)).frame(Frame::new().fill(pal().card).corner_radius(22.0)).show(ctx, |ui| {
            ui.set_width(520.0);
            glass_card(ui, 22.0, 30, |ui| {
                ui.horizontal(|ui| {
                    ui.add(egui::Image::new((logo, vec2(40.0, 40.0))));
                    ui.vertical(|ui| {
                        ui.spacing_mut().item_spacing.y = 0.0;
                        ui.label(bold("Bienvenue dans optirust", 17.0));
                        ui.label(muted(format!("Étape {} sur 4", ob.step + 1)));
                    });
                });
                ui.add_space(12.0);
                let (title, items, sel): (&str, &[&str], Option<&mut usize>) = match ob.step {
                    0 => ("Vous jouez surtout…", &["En compétition", "En streaming", "Un peu de tout"], Some(&mut ob.usage)),
                    1 => ("Votre PC est…", &["Fixe", "Portable"], Some(&mut ob.laptop)),
                    2 => ("Afficher les performances en jeu ?", &["Oui, l'overlay", "Non"], Some(&mut ob.overlay)),
                    _ => ("C'est prêt", &[], None),
                };
                ui.label(bold(title, 19.0));
                ui.add_space(10.0);
                if let Some(sel) = sel {
                    segmented(ui, "onboard_seg", sel, items, 148.0);
                } else {
                    for line in [
                        format!("Profil recommandé: {} ({count} réglages).", PROFILE_NAMES[profile]),
                        format!("Overlay: {}.", if ob.overlay == 0 { "activé, Shift+F10 en jeu" } else { "désactivé" }),
                        "Mode jeu automatique: activé (priorité haute, mémoire libérée).".to_string(),
                        if ob.laptop == 1 { "Portable: branchez le chargeur pour jouer.".to_string() } else { String::new() },
                    ] {
                        if !line.is_empty() {
                            ui.label(RichText::new(line).size(14.0));
                        }
                    }
                    ui.label(muted("Chaque réglage est sauvegardé et annulable."));
                    ui.label(muted("Defender, Windows Update et le contrôle de compte ne sont jamais touchés."));
                }
                ui.add_space(16.0);
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if ob.step < 3 {
                        if pill(ui, "Continuer", Kind::Primary).clicked() {
                            ob.step += 1;
                        }
                    } else if pill(ui, "Appliquer le profil", Kind::Primary).clicked() {
                        finish = Some(true);
                    }
                    if pill(ui, if ob.step == 0 { "Plus tard" } else { "Retour" }, Kind::Glass).clicked() {
                        if ob.step == 0 {
                            finish = Some(false);
                        } else {
                            ob.step -= 1;
                        }
                    }
                    if ob.step == 3 && pill(ui, "Terminer sans appliquer", Kind::Glass).clicked() {
                        finish = Some(false);
                    }
                });
            });
        });
        if modal.should_close() && finish.is_none() {
            finish = Some(false);
        }
        let Some(apply) = finish else { return };
        let ob = self.onboard.take().unwrap_or_default();
        self.onboarded = true;
        self.save_prefs();
        if ob.step == 3 {
            self.profile = profile;
            self.ocfg.game_mode = true;
            self.run(Act::Detect);
            if ob.overlay == 0 && !self.overlay_running() {
                self.set_overlay(true);
            }
            if apply {
                *act = Some(self.confirm_profile());
            }
        }
    }

    /// Test de 60 s: réactivité + processeur (thread), puis fluidité d'une scène animée.
    pub(crate) fn bench_card(&mut self, ui: &mut Ui, act: &mut Option<Act>) {
        let p = pal();
        let history = bench::history();
        card(ui, |ui| {
            let Some(b) = &mut self.bench else {
                ui.horizontal(|ui| {
                    ui.vertical(|ui| {
                        ui.label(bold("Test de performance (60 s)", 16.0));
                        ui.label(muted("Sans jeu: réactivité, processeur et fluidité. Lancez-le avant puis après optimisation."));
                    });
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if pill(ui, "Lancer le test", Kind::Primary).clicked() {
                            *act = Some(Act::Bench);
                        }
                    });
                });
                return;
            };
            let total = (bench::LATENCY_S + bench::CPU_S + bench::RENDER_S) as f32;
            let el = b.started.elapsed().as_secs_f32();
            ui.label(bold(
                match (&b.cpu, b.render_from) {
                    (None, _) if el < bench::LATENCY_S as f32 => "Test de réactivité… ne touchez à rien",
                    (None, _) => "Test du processeur (tous les cœurs)…",
                    _ => "Test de fluidité de l'affichage…",
                },
                16.0,
            ));
            let (bar, _) = ui.allocate_exact_size(vec2(ui.available_width(), 8.0), Sense::hover());
            ui.painter().rect_filled(bar, 4.0, p.track);
            ui.painter().rect_filled(Rect::from_min_size(bar.min, vec2(bar.width() * (el / total).min(1.0), 8.0)), 4.0, p.accent);
            if b.cpu.is_some() {
                let start = *b.render_from.get_or_insert_with(Instant::now);
                let dt = ui.input(|i| i.unstable_dt);
                if start.elapsed() > Duration::from_millis(500) {
                    b.dts.push(dt); // la première demi-seconde sert de chauffe
                }
                // Scène animée chargée: 400 formes en mouvement.
                let (scene, _) = ui.allocate_exact_size(vec2(ui.available_width(), 220.0), Sense::hover());
                let t = start.elapsed().as_secs_f32();
                let painter = ui.painter().with_clip_rect(scene);
                painter.rect_filled(scene, 14.0, Color32::from_rgb(0x14, 0x1A, 0x28));
                for i in 0..400 {
                    let f = i as f32;
                    let c = scene.center() + vec2((t * 0.7 + f * 0.37).sin() * scene.width() * 0.45, (t * 1.1 + f * 0.61).cos() * scene.height() * 0.42);
                    let col = Color32::from_rgba_unmultiplied((40 + i % 200) as u8, (120 + i % 120) as u8, 255, 90);
                    painter.circle_filled(c, 4.0 + (f * 0.13).sin().abs() * 10.0, col);
                }
                ui.ctx().request_repaint();
                if start.elapsed() >= Duration::from_secs(bench::RENDER_S) {
                    let (fps_avg, fps_low1) = bench::frames(&b.dts);
                    let (latency_avg_us, latency_p99_us, cpu_score) = b.cpu.unwrap_or_default();
                    let r = bench::BenchResult { date: now_utc(), latency_avg_us, latency_p99_us, cpu_score, fps_avg, fps_low1 };
                    let _ = bench::save(&r);
                    self.bench = None;
                    self.notify(format!("Test terminé: {:.0} FPS, réactivité {:.0} µs, processeur {:.0}.", fps_avg, latency_avg_us, cpu_score));
                }
            } else {
                ui.ctx().request_repaint_after(Duration::from_millis(250));
            }
        });
        if history.is_empty() {
            return;
        }
        let before = self.before.as_ref().map(|(d, _)| d.clone());
        section(ui, "Résultats des tests");
        card(ui, |ui| {
            let first = &history[0];
            ui.horizontal(|ui| {
                for (h, w) in [("Date", 170.0), ("Réactivité", 150.0), ("Processeur", 150.0), ("FPS moy.", 130.0), ("1 % low", 110.0)] {
                    fixed(ui, w, muted(h));
                }
            });
            for r in history.iter().rev() {
                separator(ui);
                ui.horizontal(|ui| {
                    ui.set_min_height(30.0);
                    let d = |now: f64, ref_: f64, higher: bool| {
                        if std::ptr::eq(r, first) || ref_.abs() < f64::EPSILON {
                            return RichText::new("");
                        }
                        let pct = (now - ref_) / ref_ * 100.0;
                        let c = if pct.abs() < 1.0 { p.text2 } else if (pct > 0.0) == higher { p.green } else { p.orange };
                        RichText::new(format!(" {}{pct:.0} %", if pct >= 0.0 { "+" } else { "" })).size(12.0).color(c)
                    };
                    let tag = if before.as_ref().is_some_and(|b| r.date < *b) { " · avant" } else { "" };
                    fixed(ui, 170.0, RichText::new(format!("{}{tag}", r.date.get(..16).unwrap_or(&r.date))).size(13.0));
                    for (txt, delta, w) in [
                        (format!("{:.0} µs", r.latency_avg_us), d(r.latency_avg_us, first.latency_avg_us, false), 150.0),
                        (format!("{:.0}", r.cpu_score), d(r.cpu_score, first.cpu_score, true), 150.0),
                        (format!("{:.0}", r.fps_avg), d(r.fps_avg, first.fps_avg, true), 130.0),
                        (format!("{:.0}", r.fps_low1), d(r.fps_low1, first.fps_low1, true), 110.0),
                    ] {
                        let start = ui.cursor().min.x;
                        ui.label(RichText::new(txt).size(14.0));
                        ui.label(delta);
                        let used = ui.cursor().min.x - start;
                        ui.add_space((w - used).max(0.0));
                    }
                });
            }
            ui.horizontal(|ui| {
                ui.label(muted("Écarts calculés par rapport au premier test. Réactivité: plus bas = mieux."));
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if pill(ui, "Exporter en image", Kind::Glass).clicked() {
                        *act = Some(Act::BenchImage);
                    }
                });
            });
            self.bench_rect = ui.min_rect().expand(18.0);
        });
    }

    pub(crate) fn page_sessions(&mut self, ui: &mut Ui, act: &mut Option<Act>) {
        let p = pal();
        self.bench_card(ui, act);
        ui.add_space(8.0);
        let sessions = self.sessions.get_or_insert_with(session::list).clone();
        card(ui, |ui| {
            ui.horizontal(|ui| {
                ui.vertical(|ui| {
                    ui.label(bold("Enregistrer une partie", 16.0));
                    ui.label(muted(format!(
                        "Tâche de fond active (page Overlay), puis {} en jeu pour démarrer / arrêter.",
                        self.ocfg.record_hotkey
                    )));
                });
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if pill(ui, "Actualiser", Kind::Glass).clicked() {
                        self.sessions = None;
                    }
                });
            });
        });
        if sessions.is_empty() {
            ui.add_space(30.0);
            ui.vertical_centered(|ui| ui.label(muted("Aucune session enregistrée pour le moment.")));
            return;
        }
        let before_opt = self.before.as_ref().map(|(d, _)| d.replace([':', ' '], "-"));
        let label = |s: &session::Summary| format!("{} · {}", s.game, s.date.get(..16).unwrap_or(&s.date));
        if sessions.len() >= 2 {
            ui.add_space(16.0);
            ui.horizontal(|ui| {
                ui.label(bold("Comparatif", 15.0));
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if pill(ui, "Exporter en image", Kind::Glass).on_hover_text("Enregistre le comparatif et ses graphiques en PNG, à partager.").clicked() {
                        self.export_cmp(ui.ctx());
                    }
                });
            });
            ui.add_space(4.0);
            let (a, b) = (self.cmp.0.min(sessions.len() - 1), self.cmp.1.min(sessions.len() - 1));
            // La zone capturée par « Exporter en image »: le comparatif et ses graphiques, sans le bouton.
            self.cmp_rect = ui.scope(|ui| {
                card(ui, |ui| {
                    ui.horizontal(|ui| {
                        for (title, slot, id) in [("Avant", &mut self.cmp.0, "cmp_a"), ("Après", &mut self.cmp.1, "cmp_b")] {
                            ui.label(muted(title));
                            egui::ComboBox::from_id_salt(id).width(240.0).selected_text(label(&sessions[(*slot).min(sessions.len() - 1)])).show_ui(ui, |ui| {
                                for (i, s) in sessions.iter().enumerate() {
                                    ui.selectable_value(slot, i, label(s));
                                }
                            });
                            ui.add_space(12.0);
                        }
                    });
                    ui.add_space(6.0);
                    let (sa, sb) = (&sessions[a], &sessions[b]);
                    // (libellé, avant, après, unité, plus haut = mieux)
                    let lines = [
                        ("FPS moyens", Some(sa.avg_fps), Some(sb.avg_fps), "", true),
                        ("1 % low", Some(sa.low1), Some(sb.low1), "", true),
                        ("Saccades", Some(sa.stutters as f32), Some(sb.stutters as f32), "", false),
                        ("CPU moyen", Some(sa.avg_cpu), Some(sb.avg_cpu), " %", false),
                        ("GPU moyen", sa.avg_gpu, sb.avg_gpu, " %", true),
                        ("Température GPU max", sa.max_gpu_temp, sb.max_gpu_temp, " °C", false),
                        ("Ping moyen", sa.avg_ping, sb.avg_ping, " ms", false),
                    ];
                    for (name, va, vb, unit, higher) in lines {
                        separator(ui);
                        ui.horizontal(|ui| {
                            ui.set_min_height(32.0);
                            fixed(ui, 200.0, RichText::new(name));
                            let f = |v: Option<f32>| v.map_or("—".into(), |v| format!("{v:.0}{unit}"));
                            fixed(ui, 110.0, muted(f(va)));
                            fixed(ui, 110.0, RichText::new(f(vb)).size(14.0));
                            if let (Some(x), Some(y)) = (va, vb)
                                && x.abs() > f32::EPSILON
                            {
                                let pct = (y - x) / x * 100.0;
                                let good = (pct >= 0.0) == higher;
                                let c = if pct.abs() < 1.0 { p.text2 } else if good { p.green } else { p.orange };
                                ui.label(RichText::new(format!("{}{pct:.0} %", if pct >= 0.0 { "+" } else { "" })).color(c));
                            }
                        });
                    }
                });
                let (sa, sb) = (&sessions[self.cmp.0.min(sessions.len() - 1)], &sessions[self.cmp.1.min(sessions.len() - 1)]);
                section(ui, "En graphiques");
                card(ui, |ui| {
                    compare_bars(ui, "FPS moyens", sa.avg_fps, sb.avg_fps, "");
                    ui.add_space(6.0);
                    compare_bars(ui, "1 % low", sa.low1, sb.low1, "");
                    ui.add_space(6.0);
                    compare_bars(ui, "Saccades", sa.stutters as f32, sb.stutters as f32, "");
                    ui.add_space(12.0);
                    ui.label(bold("Temps entre deux images", 14.0));
                    ui.label(muted("Gris: avant, bleu: après. Plus les barres sont à gauche et serrées, plus le jeu est fluide."));
                    ui.add_space(6.0);
                    histogram(ui, 140.0, &sa.hist, &sb.hist);
                });
            })
            .response
            .rect;
        }
        section(ui, &format!("{} session(s)", sessions.len()));
        card(ui, |ui| {
            for (i, s) in sessions.iter().enumerate() {
                if i > 0 {
                    separator(ui);
                }
                row(
                    ui,
                    &label(s),
                    |ui| {
                        ui.label(muted(format!(
                            "{:.0} min · {:.0} FPS moy. · 1 % low {:.0} · {} saccade(s)",
                            s.duration_s / 60.0,
                            s.avg_fps,
                            s.low1,
                            s.stutters
                        )));
                        if before_opt.as_ref().is_some_and(|b| s.date.as_str() < b.as_str()) {
                            ui.label(RichText::new("avant optimisation").size(11.5).color(p.orange));
                        }
                    },
                    |ui| {
                        if pill(ui, "Ouvrir", Kind::Glass).on_hover_text(s.path.display().to_string()).clicked() {
                            let opener = if cfg!(windows) { "explorer" } else { "xdg-open" };
                            let _ = std::process::Command::new(opener).arg(&s.path).spawn();
                        }
                    },
                );
            }
        });
    }

    pub(crate) fn page_settings(&mut self, ui: &mut Ui, act: &mut Option<Act>) {
        section(ui, "Apparence");
        card(ui, |ui| {
            row(
                ui,
                "Thème",
                |ui| {
                    ui.label(muted("« Système » suit le mode clair ou sombre de Windows."));
                },
                |ui| {
                    let mut theme = THEME.load(Ordering::Relaxed) as usize;
                    if segmented(ui, "theme2", &mut theme, &["Système", "Clair", "Sombre"], 90.0) {
                        self.set_theme(theme as u8);
                    }
                },
            );
            separator(ui);
            let blur = BLUR.load(Ordering::Relaxed);
            row(
                ui,
                "Flou natif (Windows 11)",
                |ui| {
                    ui.label(muted("Le bureau transparaît, flouté par Windows, derrière la fenêtre."));
                },
                |ui| {
                    ui.add_enabled_ui(cfg!(windows), |ui| {
                        if toggle(ui, blur).clicked() && !self.set_blur(!blur) && !blur {
                            self.notify("Flou natif indisponible: nécessite Windows 11 22H2 ou plus récent.");
                        }
                    });
                },
            );
        });

        section(ui, "Démarrage");
        card(ui, |ui| {
            let on = self.autostart.unwrap_or(false);
            row(
                ui,
                "Lancer la tâche de fond avec Windows",
                |ui| {
                    ui.label(muted(match self.autostart {
                        None => "Vérification…",
                        Some(_) => "Overlay, raccourcis et mode jeu dès l'ouverture de session (icône près de l'horloge).",
                    }));
                },
                |ui| {
                    ui.add_enabled_ui(self.autostart.is_some() && cfg!(windows), |ui| {
                        if toggle(ui, on).clicked() {
                            *act = Some(Act::Autostart(!on));
                        }
                    });
                },
            );
        });

        section(ui, "Configuration");
        card(ui, |ui| {
            row(
                ui,
                "Exporter",
                |ui| {
                    ui.label(muted(format!("Réglages actifs, overlay et thème dans {}", export_path().display())));
                },
                |ui| {
                    if pill(ui, "Exporter", Kind::Glass).clicked() {
                        *act = Some(Act::Export);
                    }
                },
            );
            separator(ui);
            ui.add_space(4.0);
            ui.label("Importer");
            ui.horizontal(|ui| {
                ui.add(egui::TextEdit::singleline(&mut self.import_path).desired_width(ui.available_width() - 120.0).margin(vec2(12.0, 8.0)));
                if pill(ui, "Importer", Kind::Primary).clicked() {
                    *act = Some(Act::Import(PathBuf::from(self.import_path.trim().trim_matches('"'))));
                }
            });
            ui.label(muted("Astuce: glissez-déposez un fichier .json sur la fenêtre. Les réglages système demandent confirmation."));
        });

        section(ui, "Assistance");
        card(ui, |ui| {
            row(
                ui,
                "Rapport de diagnostic",
                |ui| {
                    ui.label(muted("Vérifie mesures, droits, pilote et réglages. Envoyez le fichier créé si quelque chose ne marche pas."));
                },
                |ui| {
                    if pill(ui, "Créer", Kind::Glass).clicked() {
                        *act = Some(Act::Diagnostic);
                    }
                },
            );
            separator(ui);
            row(
                ui,
                "Assistant de démarrage",
                |ui| {
                    ui.label(muted("Les 3 questions du premier lancement."));
                },
                |ui| {
                    if pill(ui, "Relancer", Kind::Glass).clicked() {
                        self.onboard = Some(Onboard::default());
                    }
                },
            );
            separator(ui);
            row(
                ui,
                "Signaler un problème",
                |ui| {
                    ui.label(muted("Ouvre un ticket GitHub prérempli avec la version et crash.txt (écrit à côté de l'exe en cas de plantage)."));
                },
                |ui| {
                    if pill(ui, "Signaler", Kind::Glass).clicked() {
                        *act = Some(Act::Report);
                    }
                },
            );
        });

    }

    pub(crate) fn page_updates(&mut self, ui: &mut Ui, act: &mut Option<Act>) {
        let p = pal();
        card(ui, |ui| {
            ui.horizontal(|ui| {
                ui.vertical(|ui| {
                    ui.label(bold(format!("optirust {}", env!("CARGO_PKG_VERSION")), 17.0));
                    match &self.update {
                        None if self.restart_ready => ui.label(RichText::new("Changement installé: redémarrez optirust.").color(p.green)),
                        None => ui.label(muted("Depuis les versions publiées sur GitHub.")),
                        Some(Ok(None)) => ui.label(RichText::new("✔ Vous avez la dernière version.").color(p.green)),
                        Some(Ok(Some(r))) => ui.label(
                            RichText::new(format!("Version {} disponible{}.", r.tag, if r.prerelease { " (bêta)" } else { "" })).color(p.accent),
                        ),
                        Some(Err(e)) => ui.label(RichText::new(e).size(12.5).color(p.orange)),
                    };
                });
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if self.restart_ready {
                        if pill(ui, "Redémarrer", Kind::Primary).clicked() {
                            if let Ok(exe) = std::env::current_exe() {
                                let _ = std::process::Command::new(exe).spawn();
                            }
                            ui.ctx().send_viewport_cmd(egui::ViewportCommand::Close);
                        }
                    } else if let Some(Ok(Some(r))) = &self.update {
                        if pill(ui, &format!("Installer {}", r.tag), Kind::Primary).clicked() {
                            *act = Some(Act::InstallUpdate(r.clone()));
                        }
                    } else if pill(ui, "Rechercher", Kind::Glass).clicked() {
                        *act = Some(Act::CheckUpdate);
                    }
                });
            });
        });

        if let Some(Ok(Some(r))) = &self.update {
            section(ui, &format!("Nouveautés de {}", r.tag));
            card(ui, |ui| {
                let notes = r.notes.trim();
                ui.label(if notes.is_empty() { muted("Pas de notes pour cette version.") } else { RichText::new(notes).size(13.5) });
            });
        }

        section(ui, "Options");
        card(ui, |ui| {
            let mut changed = false;
            for (n, (title, sub, v)) in [
                ("Vérifier au démarrage", "Une notification signale chaque nouvelle version. Rien n'est installé sans votre clic.", &mut self.auto_check),
                ("Canal bêta", "Recevoir aussi les versions de test, avant tout le monde. Moins stables.", &mut self.beta),
            ]
            .into_iter()
            .enumerate()
            {
                if n > 0 {
                    separator(ui);
                }
                row(
                    ui,
                    title,
                    |ui| {
                        ui.label(muted(sub));
                    },
                    |ui| {
                        if toggle(ui, *v).clicked() {
                            *v = !*v;
                            changed = true;
                        }
                    },
                );
            }
            if changed {
                self.update = None;
                self.save_prefs();
            }
        });

        section(ui, "Version précédente");
        card(ui, |ui| {
            let dir = std::env::current_exe().ok().and_then(|e| e.parent().map(PathBuf::from)).unwrap_or_default();
            let has = agent::has_backup(&dir);
            row(
                ui,
                "Revenir en arrière",
                |ui| {
                    ui.label(muted(if has {
                        "Remet la version d'avant la dernière mise à jour. Recliquez pour revenir à la nouvelle."
                    } else {
                        "Disponible après une première mise à jour."
                    }));
                },
                |ui| {
                    ui.add_enabled_ui(has && !self.restart_ready, |ui| {
                        if pill(ui, "Revenir", Kind::Glass).clicked() {
                            *act = Some(Act::Confirm(Confirm {
                                title: "Revenir à la version précédente ?".into(),
                                body: "optirust devra redémarrer. Vos réglages et sauvegardes sont conservés.".into(),
                                danger: false,
                                then: Box::new(Act::Rollback),
                            }));
                        }
                    });
                },
            );
        });
        ui.label(muted("Publier: montez `version` dans Cargo.toml et envoyez sur main, GitHub publie seul. Version « 0.3.0-beta » = canal bêta."));
    }

    pub(crate) fn page_overlay(&mut self, ui: &mut Ui, act: &mut Option<Act>) {
        let tab = self.sub[Page::Overlay as usize];
        let p = pal();
        let running = self.overlay_running();
        let full = ui.available_width();
        let left_w = (full * 0.52).clamp(420.0, (full - 300.0).max(420.0));
        let mut preview = OverlayCfg::default();
        ui.horizontal_top(|ui| {
            ui.vertical(|ui| {
                ui.set_width(left_w);
                if tab == 0 {
                card(ui, |ui| {
                    row(
                        ui,
                        "Overlay et tâche de fond",
                        |ui| {
                            let (dot, _) = ui.allocate_exact_size(vec2(8.0, 8.0), Sense::hover());
                            ui.painter().circle_filled(dot.center(), 4.0, if running { p.green } else { p.text2 });
                            ui.label(muted(if running { "Actif (icône près de l'horloge)" } else { "Arrêté" }));
                        },
                        |ui| {
                            if toggle(ui, running).clicked() {
                                *act = Some(Act::Overlay(!running));
                            }
                        },
                    );
                    for (slot, title, sub) in [
                        (0u8, "Raccourci afficher / masquer", "Fonctionne même quand le jeu a le focus."),
                        (1, "Raccourci enregistrer une session", "Pastille rouge pendant l'enregistrement."),
                        (2, "Raccourci boost", "Libère la mémoire en attente en jeu, sans ouvrir optirust."),
                    ] {
                        separator(ui);
                        ui.horizontal(|ui| {
                            ui.set_min_height(46.0);
                            ui.vertical(|ui| {
                                // Laisse la place des touches et du bouton à droite: le texte passe à la ligne.
                                ui.set_max_width((ui.available_width() - 240.0).max(160.0));
                                ui.add_space(4.0);
                                ui.label(title);
                                ui.label(muted(sub));
                            });
                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                if self.capturing == Some(slot) {
                                    if pill(ui, "Annuler", Kind::Glass).clicked() {
                                        self.capturing = None;
                                    }
                                    ui.label(RichText::new("Appuyez sur la combinaison…").color(p.accent));
                                } else {
                                    if pill(ui, "Modifier", Kind::Glass).clicked() {
                                        self.capturing = Some(slot);
                                        self.hotkey_error = None;
                                    }
                                    let keys = self.ocfg.hotkey_slot(slot).clone();
                                    for k in keys.split('+').collect::<Vec<_>>().iter().rev() {
                                        keycap(ui, k);
                                    }
                                }
                            });
                        });
                    }
                    if let Some(e) = &self.hotkey_error {
                        ui.label(RichText::new(e).size(12.0).color(p.red));
                    }
                    separator(ui);
                    row(
                        ui,
                        "Seulement en jeu",
                        |ui| {
                            ui.label(muted("Masqué hors des jeux détectés (page Jeux) ou ayant un profil."));
                        },
                        |ui| {
                            if toggle(ui, self.ocfg.only_in_game).clicked() {
                                self.ocfg.only_in_game = !self.ocfg.only_in_game;
                            }
                        },
                    );
                    ui.horizontal(|ui| {
                        fixed(ui, 140.0, RichText::new("Rafraîchissement"));
                        ui.add(egui::Slider::new(&mut self.ocfg.interval_ms, 100..=2000).suffix(" ms"));
                    });
                    separator(ui);
                    let placing = self.ocfg.place_mode;
                    row(
                        ui,
                        "Placer à la souris",
                        |ui| {
                            ui.label(muted(if placing {
                                "Glissez l'overlay à l'écran, puis clic droit dessus (ou Valider)."
                            } else {
                                "Déplacez l'overlay directement à l'écran."
                            }));
                        },
                        |ui| {
                            let label = if self.ocfg.place_mode { "Valider" } else { "Placer" };
                            if pill(ui, label, if self.ocfg.place_mode { Kind::Primary } else { Kind::Glass }).clicked() {
                                self.ocfg.place_mode = !self.ocfg.place_mode;
                                if self.ocfg.place_mode && !running {
                                    *act = Some(Act::Overlay(true));
                                }
                            }
                        },
                    );
                });
                }

                if tab == 3 {
                section(ui, "Lecture en cours (Spotify, navigateur…)");
                card(ui, |ui| {
                    row(
                        ui,
                        "Afficher le morceau quand il change",
                        |ui| {
                            ui.label(muted("Pochette, titre, artiste, boutons précédent / pause / suivant et progression. Fonctionne avec la tâche de fond active."));
                        },
                        |ui| {
                            if toggle(ui, self.ocfg.media_flyout).clicked() {
                                self.ocfg.media_flyout = !self.ocfg.media_flyout;
                                if self.ocfg.media_flyout && !self.overlay_running() {
                                    *act = Some(Act::Overlay(true));
                                }
                            }
                        },
                    );
                    separator(ui);
                    ui.add_enabled_ui(self.ocfg.media_flyout, |ui| {
                        ui.horizontal_wrapped(|ui| {
                            ui.label("Position");
                            for (i, label) in ["Haut gauche", "Haut centre", "Haut droite", "Bas gauche", "Bas centre", "Bas droite"].iter().enumerate() {
                                if chip(ui, label, self.ocfg.media_pos == i as u8) {
                                    self.ocfg.media_pos = i as u8;
                                }
                            }
                        });
                        ui.horizontal(|ui| {
                            ui.label("Durée");
                            ui.add(egui::Slider::new(&mut self.ocfg.media_secs, 2..=15).suffix(" s"));
                        });
                    });
                });
                }

                if tab == 1 || tab == 2 {
                section(ui, "Profil");
                card(ui, |ui| {
                    ui.horizontal_wrapped(|ui| {
                        if chip(ui, "Global", self.oprofile.is_none()) {
                            self.oprofile = None;
                        }
                        for k in self.ocfg.games.keys().cloned().collect::<Vec<_>>() {
                            if chip(ui, k.trim_end_matches(".exe"), self.oprofile.as_ref() == Some(&k)) {
                                self.oprofile = Some(k);
                            }
                        }
                    });
                    let free: Vec<String> = self.ocfg.game_exes.iter().filter(|g| !self.ocfg.games.contains_key(*g)).cloned().collect();
                    ui.horizontal(|ui| {
                        if free.is_empty() {
                            ui.label(muted("Détectez vos jeux (page Jeux) pour créer un profil par jeu."));
                        } else {
                            egui::ComboBox::from_id_salt("add_profile").selected_text("＋ Profil pour un jeu…").width(220.0).show_ui(ui, |ui| {
                                for g in &free {
                                    if ui.selectable_label(false, g).clicked() {
                                        let mut prof = self.ocfg.clone();
                                        (prof.games, prof.game_exes, prof.close_apps) = Default::default();
                                        self.ocfg.games.insert(g.clone(), prof);
                                        self.oprofile = Some(g.clone());
                                    }
                                }
                            });
                        }
                        if let Some(k) = self.oprofile.clone() {
                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                if pill(ui, "Supprimer ce profil", Kind::Glass).clicked() {
                                    self.ocfg.games.remove(&k);
                                    self.oprofile = None;
                                }
                            });
                        }
                    });
                    ui.label(muted(match &self.oprofile {
                        None => "Réglages ci-dessous utilisés pour tous les jeux sans profil.".to_string(),
                        Some(k) => format!("Réglages ci-dessous utilisés quand {k} est au premier plan."),
                    }));
                });
                }
                let oc = match self.oprofile.as_ref().filter(|k| self.ocfg.games.contains_key(*k)) {
                    Some(k) => self.ocfg.games.get_mut(k).expect("profil vérifié"),
                    None => &mut self.ocfg,
                };
                if (tab == 1 || tab == 2)
                    && let Some(k) = &self.oprofile
                {
                    section(ui, &format!("Mode jeu pour {}", k.trim_end_matches(".exe")));
                    card(ui, |ui| {
                        for (n, (title, v)) in [("Priorité haute", &mut oc.boost), ("Libérer la mémoire en attente", &mut oc.purge_standby)].into_iter().enumerate() {
                            if n > 0 {
                                separator(ui);
                            }
                            row(ui, title, |ui| {
                                ui.label(muted("Appliqué automatiquement quand ce jeu se lance (mode jeu activé)."));
                            }, |ui| {
                                if toggle(ui, *v).clicked() {
                                    *v = !*v;
                                }
                            });
                        }
                    });
                }

                if tab == 1 {
                section(ui, "Position");
                card(ui, |ui| {
                    ui.horizontal(|ui| {
                        // Mini écran: un clic sur un coin place l'overlay.
                        let (scr, _) = ui.allocate_exact_size(vec2(150.0, 86.0), Sense::hover());
                        paint_glass(ui, scr, 10.0, p.glass_hi, p.hl);
                        for c in 0..4u8 {
                            let x = if c % 2 == 0 { scr.left() + 22.0 } else { scr.right() - 22.0 };
                            let y = if c < 2 { scr.top() + 18.0 } else { scr.bottom() - 18.0 };
                            let r = Rect::from_center_size(pos2(x, y), vec2(30.0, 20.0));
                            let resp = ui.interact(r, ui.scope_id().with(("corner", c)), Sense::click()).on_hover_cursor(CursorIcon::PointingHand);
                            let fill = if oc.corner == c {
                                p.accent
                            } else if resp.hovered() {
                                p.accent.gamma_multiply(0.4)
                            } else {
                                p.track
                            };
                            ui.painter().rect_filled(r, 5.0, fill);
                            if resp.clicked() {
                                oc.corner = c;
                            }
                        }
                        ui.add_space(12.0);
                        ui.vertical(|ui| {
                            ui.label(muted("Décalage horizontal"));
                            ui.add(egui::Slider::new(&mut oc.offset[0], 0.0..=400.0).suffix(" px"));
                            ui.label(muted("Décalage vertical"));
                            ui.add(egui::Slider::new(&mut oc.offset[1], 0.0..=400.0).suffix(" px"));
                        });
                    });
                });

                section(ui, "Apparence");
                card(ui, |ui| {
                    let mut layout = oc.horizontal as usize;
                    if segmented(ui, "disposition", &mut layout, &["Vertical", "Horizontal"], 120.0) {
                        oc.horizontal = layout == 1;
                    }
                    ui.add_space(4.0);
                    let slider = |ui: &mut Ui, label: &str, w: egui::Slider| {
                        ui.horizontal(|ui| {
                            fixed(ui, 140.0, RichText::new(label));
                            ui.add(w);
                        });
                    };
                    slider(ui, "Taille", egui::Slider::new(&mut oc.scale, 0.6..=2.5).fixed_decimals(2).suffix("×"));
                    slider(ui, "Arrondi", egui::Slider::new(&mut oc.radius, 0.0..=30.0).suffix(" px"));
                    let mut opacity = oc.bg[3] as f32 / 2.55;
                    slider(ui, "Opacité du fond", egui::Slider::new(&mut opacity, 0.0..=100.0).fixed_decimals(0).suffix(" %"));
                    oc.bg[3] = (opacity * 2.55).round() as u8;
                    slider(ui, "Objectif FPS", egui::Slider::new(&mut oc.fps_target, 30..=360).suffix(" FPS"));
                    slider(ui, "Alerte GPU (0 = jamais)", egui::Slider::new(&mut oc.alert_temp, 0..=100).suffix(" °C"));
                    ui.horizontal(|ui| {
                        fixed(ui, 140.0, RichText::new("Couleurs"));
                        let mut bg = [oc.bg[0], oc.bg[1], oc.bg[2]];
                        egui::color_picker::color_edit_button_srgb(ui, &mut bg).on_hover_text("Fond");
                        oc.bg[..3].copy_from_slice(&bg);
                        egui::color_picker::color_edit_button_srgb(ui, &mut oc.text).on_hover_text("Texte");
                        egui::color_picker::color_edit_button_srgb(ui, &mut oc.accent).on_hover_text("Graphique");
                        ui.label(muted("fond · texte · graphique"));
                    });
                    separator(ui);
                    for (label, sub, v) in [
                        ("Effet verre", "Reflet et liseré lumineux", &mut oc.glass),
                        ("Étiquettes", "FPS, CPU, GPU… devant chaque valeur", &mut oc.labels),
                        ("Graphique des temps d'image", "Repère les saccades d'un coup d'œil", &mut oc.graph),
                        ("Graphique des températures", "GPU (sinon processeur) sur la dernière minute, avec le seuil d'alerte", &mut oc.temp_graph),
                        ("Couleur selon les FPS", "Vert si l'objectif est atteint, puis orange, puis rouge", &mut oc.color_fps),
                        ("Alerte chute de FPS", "Cadre rouge clignotant sous la moitié de l'objectif", &mut oc.alert_fps),
                    ] {
                        row(
                            ui,
                            label,
                            |ui| {
                                ui.label(muted(sub));
                            },
                            |ui| {
                                if toggle(ui, *v).clicked() {
                                    *v = !*v;
                                }
                            },
                        );
                    }
                });
                }

                if tab == 2 {
                section(ui, "Mesures affichées");
                card(ui, |ui| {
                    let n = oc.metrics.len();
                    let mut swap = None;
                    for i in 0..n {
                        if i > 0 {
                            separator(ui);
                        }
                        let (m, on) = oc.metrics[i];
                        row(
                            ui,
                            m.title(),
                            |ui| {
                                ui.label(muted(m.label()));
                            },
                            |ui| {
                                if toggle(ui, on).clicked() {
                                    oc.metrics[i].1 = !on;
                                }
                                ui.add_space(6.0);
                                if ui.add_enabled(i + 1 < n, egui::Button::new("↓").frame(false)).on_hover_text("Descendre").clicked() {
                                    swap = Some((i, i + 1));
                                }
                                if ui.add_enabled(i > 0, egui::Button::new("↑").frame(false)).on_hover_text("Monter").clicked() {
                                    swap = Some((i, i - 1));
                                }
                            },
                        );
                    }
                    if let Some((a, b)) = swap {
                        oc.metrics.swap(a, b);
                    }
                });
                }
                if tab == 0 {
                ui.add_space(10.0);
                if pill(ui, "Réinitialiser l'overlay", Kind::Glass).clicked() {
                    oc.reset_look();
                }
                }
                preview = oc.clone();
            });

            ui.add_space(16.0);
            ui.vertical(|ui| {
                ui.label(bold("Aperçu", 15.0));
                let w = ui.available_width();
                let (screen, _) = ui.allocate_exact_size(vec2(w, w * 9.0 / 16.0), Sense::hover());
                // Scène de jeu factice derrière l'overlay.
                ui.painter().rect_filled(screen, 14.0, Color32::from_rgb(0x1A, 0x22, 0x33));
                let clip = ui.painter().with_clip_rect(screen.shrink(2.0));
                clip.add(glass::blob(screen.left_bottom() + vec2(w * 0.2, -10.0), w * 0.55, Color32::from_rgba_unmultiplied(255, 120, 40, 120)));
                clip.add(glass::blob(screen.right_top() + vec2(-w * 0.25, 20.0), w * 0.5, Color32::from_rgba_unmultiplied(40, 120, 255, 130)));
                clip.add(glass::blob(screen.center(), w * 0.3, Color32::from_rgba_unmultiplied(120, 220, 160, 60)));
                ui.painter().rect_stroke(screen, 14.0, Stroke::new(1.0, p.rim), egui::StrokeKind::Inside);
                ui.painter().text(screen.right_bottom() + vec2(-14.0, -12.0), Align2::RIGHT_BOTTOM, "Aperçu en direct", FontId::proportional(12.0), Color32::from_white_alpha(200));
                // Aperçu à l'échelle d'un écran 1920 px de large (agrandi pour rester lisible).
                let k = (w / 1920.0 * 2.2).clamp(0.45, 1.0);
                let mut cfg = preview.clone();
                cfg.scale *= k;
                let off = vec2(cfg.offset[0], cfg.offset[1]) * w / 1920.0 + vec2(10.0, 10.0);
                let size = self.preview_size;
                let x = if cfg.corner.is_multiple_of(2) { screen.left() + off.x } else { screen.right() - off.x - size.x };
                let y = if cfg.corner < 2 { screen.top() + off.y } else { screen.bottom() - off.y - size.y };
                let mut child = ui.new_child(UiBuilder::new().max_rect(Rect::from_min_size(pos2(x, y), vec2(600.0, 600.0))));
                child.set_clip_rect(screen);
                self.preview_size = overlay::draw(&mut child, &cfg, &Sample::demo(self.started.elapsed().as_secs_f64()));
                ui.ctx().request_repaint_after(Duration::from_millis(cfg.interval_ms as u64));
                ui.add_space(8.0);
                card_with(ui, 18.0, 14, |ui| {
                    ui.label(bold("Bon à savoir", 14.0));
                    for t in [
                        "Jeu en mode « plein écran fenêtré » (borderless) ou fenêtré: un jeu en plein écran exclusif passe au-dessus de toute fenêtre.",
                        "Le réglage GAME-04 force le plein écran exclusif: désactivez-le si l'overlay n'apparaît pas.",
                        "FPS mesurés sans injection, via les événements graphiques de Windows (DirectX, Vulkan, OpenGL): aucun risque avec les anti-triche.",
                        "Ping: vers le serveur avec lequel le jeu échange le plus, sinon 1.1.1.1 (certains serveurs ne répondent pas au ping).",
                        "Température CPU: capteur ACPI de Windows, approximative et absente sur certains PC.",
                    ] {
                        ui.label(muted(format!("• {t}")));
                    }
                });
            });
        });
    }

    pub(crate) fn page_network(&mut self, ui: &mut Ui, act: &mut Option<Act>) {
        let tab = self.sub[Page::Network as usize];
        let p = pal();
        let active = |ip: &str| self.backup.keys().any(|k| k.starts_with("DNS-01|cmd|") && k.contains(&format!("'{ip}'")));
        let best = self.dns.iter().enumerate().filter_map(|(i, v)| v.flatten().map(|ms| (i, ms))).min_by(|a, b| a.1.total_cmp(&b.1)).map(|x| x.0);
        let max = self.dns.iter().filter_map(|v| v.flatten()).fold(1.0_f64, f64::max);
        if tab == 0 {
        card(ui, |ui| {
            ui.horizontal(|ui| {
                ui.vertical(|ui| {
                    ui.label(bold("Test des serveurs DNS", 16.0));
                    ui.label(muted("Temps de connexion mesuré depuis ce PC (meilleur de 3 essais)."));
                });
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if pill(ui, "Lancer le test", Kind::Primary).clicked() {
                        *act = Some(Act::DnsTest);
                    }
                });
            });
            ui.add_space(6.0);
            for (i, (name, ip, _)) in sys::DNS.iter().enumerate() {
                separator(ui);
                ui.horizontal(|ui| {
                    ui.set_min_height(44.0);
                    fixed(ui, 110.0, RichText::new(*name).size(14.0));
                    fixed(ui, 120.0, muted(*ip));
                    let (rect, _) = ui.allocate_exact_size(vec2(200.0, 8.0), Sense::hover());
                    ui.painter().rect_filled(rect, 4.0, p.track);
                    let txt = match self.dns[i] {
                        Some(Some(ms)) => {
                            let w = rect.width() * (ms / max) as f32;
                            let c = if Some(i) == best { p.green } else { p.accent };
                            ui.painter().rect_filled(Rect::from_min_size(rect.min, vec2(w.max(8.0), 8.0)), 4.0, c);
                            format!("{ms:.1} ms")
                        }
                        Some(None) => "injoignable".into(),
                        None => "—".into(),
                    };
                    fixed(ui, 80.0, RichText::new(txt).size(13.0));
                    if Some(i) == best {
                        ui.label(RichText::new("Le plus rapide").size(12.0).color(p.green));
                    }
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if active(ip) {
                            ui.label(RichText::new("✔ Actif").color(p.green));
                        } else if pill(ui, "Utiliser", Kind::Glass).clicked() {
                            *act = Some(Act::DnsSet(i));
                        }
                    });
                });
            }
        });
        section(ui, "DNS automatique");
        card(ui, |ui| {
            row(
                ui,
                "Revenir au DNS fourni par votre box",
                |ui| {
                    ui.label(muted("Rétablit la configuration automatique (DHCP) des cartes réseau."));
                },
                |ui| {
                    if pill(ui, "Rétablir", Kind::Glass).clicked() {
                        *act = Some(Act::Restore(vec!["DNS-01".into()]));
                    }
                },
            );
        });
        }
        if tab == 2 {
        section(ui, "Profil de connexion");
        card(ui, |ui| {
            for (i, (title, sub, ..)) in TOOLS.iter().enumerate().filter(|(_, t)| t.4 == 2) {
                if title == &NET_DL {
                    separator(ui);
                }
                row(
                    ui,
                    title,
                    |ui| {
                        ui.label(muted(*sub));
                    },
                    |ui| {
                        if pill(ui, "Appliquer", Kind::Glass).clicked() {
                            *act = Some(Act::Tool(i));
                        }
                    },
                );
            }
        });
        }
        if tab == 0 {
        ui.add_space(6.0);
        ui.label(muted("Les réglages réseau (Nagle, carte réseau, NetBIOS…) sont dans Optimisations > Réseau."));
        }
    if tab == 1 { self.net_ping(ui, act); } else if tab == 3 { self.net_wifi(ui); }
    }

    pub(crate) fn page_clean(&mut self, ui: &mut Ui, act: &mut Option<Act>) {
        let tab = self.sub[Page::Clean as usize];
        if tab == 0 {
        card(ui, |ui| {
            ui.label(bold("Fichiers temporaires et caches de shaders", 16.0));
            ui.label(muted("Dossiers temporaires de Windows, caches DirectX, NVIDIA et AMD. Les fichiers en cours d'utilisation sont ignorés."));
            ui.add_space(4.0);
            separator(ui);
            row(
                ui,
                "Nettoyage approfondi",
                |ui| {
                    ui.label(muted("Ajoute mises à jour téléchargées, rapports de plantage et miniatures."));
                },
                |ui| {
                    if toggle(ui, self.extended).clicked() {
                        self.extended = !self.extended;
                        self.estimate = None;
                    }
                },
            );
            separator(ui);
            let on = self.clean_sched.unwrap_or(false);
            row(
                ui,
                "Chaque semaine automatiquement",
                |ui| {
                    ui.label(muted("Dimanche à 12 h (ou au démarrage suivant si le PC était éteint). Nettoyage normal, sans l'approfondi."));
                },
                |ui| {
                    ui.add_enabled_ui(self.clean_sched.is_some() && cfg!(windows), |ui| {
                        if toggle(ui, on).clicked() {
                            *act = Some(Act::CleanSched(!on));
                        }
                    });
                },
            );
            separator(ui);
            ui.add_space(6.0);
            ui.horizontal(|ui| {
                if pill(ui, "Analyser", Kind::Glass).clicked() {
                    *act = Some(Act::Estimate);
                }
                if pill(ui, "Nettoyer", Kind::Primary).clicked() {
                    *act = Some(Act::Confirm(Confirm {
                        title: "Supprimer ces fichiers ?".into(),
                        body: "Les fichiers supprimés ne peuvent pas être récupérés. Les caches de shaders se reconstruisent au prochain lancement des jeux (premier lancement un peu plus long).".into(),
                        danger: true,
                        then: Box::new(Act::Clean),
                    }));
                }
                if let Some(e) = self.estimate {
                    ui.add_space(8.0);
                    ui.label(bold(format!("{:.0} Mo", e as f64 / 1e6), 17.0));
                    ui.label(muted(if e == 0 { "rien à libérer" } else { "à libérer" }));
                }
            });
        });
        }
        if tab == 1 {
        section(ui, "Raccourcis cassés");
        card(ui, |ui| {
            row(
                ui,
                "Bureau et menu Démarrer",
                |ui| {
                    ui.label(muted("Raccourcis vers des programmes qui n'existent plus."));
                },
                |ui| {
                    if pill(ui, "Rechercher", Kind::Glass).clicked() {
                        *act = Some(Act::ScanShortcuts);
                    }
                },
            );
            if let Some(v) = &self.shortcuts {
                if v.is_empty() {
                    ui.label(muted("Aucun raccourci cassé (ou recherche en cours)."));
                } else {
                    for path in v {
                        separator(ui);
                        ui.label(muted(path.display().to_string()));
                    }
                    ui.add_space(4.0);
                    if pill(ui, &format!("Mettre {} raccourci(s) à la corbeille", v.len()), Kind::Danger).clicked() {
                        *act = Some(Act::Trash(v.clone()));
                    }
                }
            }
        });
        }
        if tab == 2 {
        section(ui, "Applications préinstallées");
        card(ui, |ui| {
            ui.label(muted("Suppression pour votre compte uniquement. Réinstallables depuis le Microsoft Store."));
            ui.add_space(4.0);
            for (i, (_, label)) in sys::BLOAT.iter().enumerate() {
                separator(ui);
                row(ui, label, |_| {}, |ui| {
                    if toggle(ui, self.bloat[i]).clicked() {
                        self.bloat[i] = !self.bloat[i];
                    }
                });
            }
            separator(ui);
            ui.add_space(6.0);
            let pkgs: Vec<&'static str> = sys::BLOAT.iter().zip(&self.bloat).filter(|x| *x.1).map(|x| x.0.0).collect();
            let n = pkgs.len();
            if ui.add_enabled_ui(n > 0, |ui| pill(ui, &format!("Supprimer la sélection ({n})"), Kind::Danger)).inner.clicked() {
                *act = Some(Act::Confirm(Confirm {
                    title: format!("Supprimer {n} application(s) ?"),
                    body: "Cette action ne peut pas être annulée par optirust. Il faudra les réinstaller depuis le Microsoft Store.".into(),
                    danger: true,
                    then: Box::new(Act::Debloat(pkgs)),
                }));
            }
        });
        }
    }

    pub(crate) fn page_apps(&mut self, ui: &mut Ui, act: &mut Option<Act>) {
        let tab = self.sub[Page::Apps as usize];
        if self.startup.is_none() && !self.apps_loading {
            *act = Some(Act::LoadApps);
        }
        if tab <= 1 || tab == 4 || tab == 5 {
        card(ui, |ui| {
            row(
                ui,
                "Programmes de ce PC",
                |ui| {
                    ui.label(muted(if self.apps_loading { "Chargement…" } else { "Lus dans le registre et les dossiers Démarrage de Windows." }));
                },
                |ui| {
                    if pill(ui, "Actualiser", Kind::Glass).clicked() {
                        *act = Some(Act::LoadApps);
                    }
                },
            );
        });
        }

        if tab == 0 {
        section(ui, "Démarrage de Windows");
        card(ui, |ui| {
            ui.label(muted("Désactiver un programme l'empêche seulement de se lancer avec Windows, comme dans le Gestionnaire des tâches. Réactivable à tout moment."));
            let list = self.startup.as_deref().unwrap_or_default();
            if list.is_empty() && !self.apps_loading {
                ui.label(muted("Aucun programme au démarrage."));
            }
            for (i, it) in list.iter().enumerate() {
                separator(ui);
                let cmd: String = it.command.chars().take(90).collect();
                let more = if it.command.chars().count() > 90 { "…" } else { "" };
                row(
                    ui,
                    &it.name,
                    |ui| {
                        ui.label(muted(format!("{} · {cmd}{more}", it.location)));
                    },
                    |ui| {
                        if toggle(ui, it.enabled).clicked() {
                            *act = Some(Act::Startup(i, !it.enabled));
                        }
                    },
                );
            }
        });
        }

        if tab == 1 {
        section(ui, "Programmes installés");
        card(ui, |ui| {
            ui.add(egui::TextEdit::singleline(&mut self.prog_filter).hint_text("🔍  Filtrer par nom ou éditeur").desired_width(300.0).margin(vec2(12.0, 8.0)));
            let f = self.prog_filter.to_lowercase();
            let list = self.programs.as_deref().unwrap_or_default();
            for (i, pr) in list.iter().enumerate().filter(|(_, pr)| f.is_empty() || pr.name.to_lowercase().contains(&f) || pr.publisher.to_lowercase().contains(&f)) {
                separator(ui);
                let size = match pr.size_mb {
                    Some(mb) if mb >= 1024.0 => format!(" · {:.1} Go", mb / 1024.0),
                    Some(mb) => format!(" · {mb:.0} Mo"),
                    None => String::new(),
                };
                row(
                    ui,
                    &pr.name,
                    |ui| {
                        ui.label(muted(format!("{}{size}", pr.publisher)));
                    },
                    |ui| {
                        if pill(ui, "Désinstaller", Kind::Glass).clicked() {
                            *act = Some(Act::Confirm(Confirm {
                                title: format!("Désinstaller {} ?", pr.name),
                                body: "Le désinstalleur du programme va s'ouvrir: suivez ses étapes. optirust ne peut pas annuler une désinstallation.".into(),
                                danger: true,
                                then: Box::new(Act::Uninstall(i)),
                            }));
                        }
                    },
                );
            }
        });
        }

        if tab == 2 {
        section(ui, "Installer des applications");
        card(ui, |ui| {
            ui.label(muted("Téléchargées depuis les sources officielles avec winget, l'installateur de Windows. Cochez puis installez."));
            let mut cats: Vec<&str> = WINGET.iter().map(|w| w.0).collect();
            cats.dedup();
            for cat in cats {
                ui.add_space(6.0);
                ui.label(RichText::new(cat).size(12.5).color(pal().text2));
                ui.horizontal_wrapped(|ui| {
                    for (_, name, id) in WINGET.iter().filter(|w| w.0 == cat) {
                        let on = self.winget.iter().any(|x| x == id);
                        if chip(ui, name, on) {
                            if on {
                                self.winget.retain(|x| x != id);
                            } else {
                                self.winget.push(id.to_string());
                            }
                        }
                    }
                });
            }
            let custom: Vec<String> = self.winget.iter().filter(|x| !WINGET.iter().any(|w| w.2 == x.as_str())).cloned().collect();
            ui.add_space(6.0);
            ui.label(RichText::new("Autre application (identifiant winget, ex: Mozilla.Firefox)").size(12.5).color(pal().text2));
            ui.horizontal_wrapped(|ui| {
                for id in custom {
                    if chip(ui, &format!("{id}  ✕"), true) {
                        self.winget.retain(|x| *x != id);
                    }
                }
                ui.add(egui::TextEdit::singleline(&mut self.winget_id).desired_width(220.0).hint_text("Éditeur.Application"));
                let id = self.winget_id.trim().to_string();
                if pill(ui, "Ajouter", Kind::Glass).clicked() && extra::winget_id_ok(&id) && !self.winget.contains(&id) {
                    self.winget.push(id);
                    self.winget_id.clear();
                }
            });
            ui.add_space(8.0);
            ui.horizontal(|ui| {
                let n = self.winget.len();
                ui.add_enabled_ui(n > 0, |ui| {
                    if pill(ui, &format!("Installer ({n})"), Kind::Primary).clicked() {
                        *act = Some(Act::Winget(true));
                    }
                    if pill(ui, &format!("Désinstaller ({n})"), Kind::Glass).clicked() {
                        *act = Some(Act::Confirm(Confirm {
                            title: format!("Désinstaller {n} application(s) ?"),
                            body: "Les applications cochées seront désinstallées avec winget.".into(),
                            danger: true,
                            then: Box::new(Act::Winget(false)),
                        }));
                    }
                });
            });
        });
        }
    match tab { 3 => self.apps_upgrades(ui, act), 6 => self.apps_services(ui, act), 4 | 5 => self.page_apps_extra(ui, act, tab), _ => {} }
    }

    pub(crate) fn page_apps_extra(&mut self, ui: &mut Ui, act: &mut Option<Act>, tab: usize) {
        let p = pal();
        if tab == 4 {
        section(ui, "Pilotes");
        card(ui, |ui| {
            ui.label(muted("Carte graphique, réseau, son et Bluetooth. Plus de 2 ans: vérifiez s'il existe une version plus récente chez le fabricant."));
            let today = now_utc();
            let list = self.drivers.as_deref().unwrap_or_default();
            if list.is_empty() {
                ui.label(muted(if self.apps_loading { "Lecture des pilotes…" } else { "Aucun pilote trouvé." }));
            }
            for d in list {
                separator(ui);
                let old = d.old(&today);
                row(
                    ui,
                    &d.device,
                    |ui| {
                        ui.horizontal(|ui| {
                            ui.label(muted(format!("{} · {} · version {} du {}", d.class, d.maker, d.version, d.date)));
                            if old {
                                ui.label(RichText::new("ancien").size(12.0).color(p.orange));
                            }
                        });
                    },
                    |ui| {
                        if pill(ui, "Mettre à jour", if old { Kind::Primary } else { Kind::Glass }).clicked() {
                            *act = Some(Act::Open(d.update_url().into()));
                        }
                    },
                );
            }
        });
        }

        if tab == 5 {
        section(ui, "Tâches planifiées");
        card(ui, |ui| {
            ui.label(muted("Tâches ajoutées par vos logiciels (mises à jour, lanceurs…). Celles de Windows ne sont pas montrées. Réactivables à tout moment."));
            for (i, t) in self.tasks.as_deref().unwrap_or_default().iter().enumerate() {
                separator(ui);
                row(
                    ui,
                    &t.name,
                    |ui| {
                        ui.label(muted(format!("Dossier {}", t.path)));
                    },
                    |ui| {
                        if toggle(ui, t.enabled).clicked() {
                            *act = Some(Act::Task(i, !t.enabled));
                        }
                    },
                );
            }
        });
        }
    }

    /// Contrôleur de disque: disques, analyse, navigation dans les dossiers, extensions et types.
    pub(crate) fn disk_space(&mut self, ui: &mut Ui, act: &mut Option<Act>) {
        let p = pal();
        if self.drives.is_none() {
            self.drives = Some(vec![]);
            self.bg(|| Msg::Drives(disk::drives()));
        }
        let busy = self.disk_prog.is_some();
        section(ui, "Contrôleur de disque");
        card(ui, |ui| {
            for d in self.drives.as_deref().unwrap_or_default() {
                let used = d.total.saturating_sub(d.free);
                let frac = if d.total > 0 { used as f32 / d.total as f32 } else { 0.0 };
                ui.horizontal(|ui| {
                    ui.label(RichText::new("💽").size(20.0));
                    ui.vertical(|ui| {
                        ui.spacing_mut().item_spacing.y = 1.0;
                        ui.label(bold(format!("{} ({})", d.label, d.root.trim_end_matches('\\')), 14.5));
                        ui.label(muted(format!("{} libres sur {} · {}", human(d.free), human(d.total), d.fs)));
                    });
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if !busy && pill(ui, "Analyser", Kind::Primary).clicked() {
                            *act = Some(Act::Analyze(d.root.clone()));
                        }
                        ui.label(RichText::new(format!("{:.0} %", frac * 100.0)).size(13.0));
                        let (r, _) = ui.allocate_exact_size(vec2(ui.available_width().min(320.0) - 10.0, 10.0), Sense::hover());
                        ui.painter().rect_filled(r, 5.0, p.track);
                        let c = if frac > 0.9 { p.red } else if frac > 0.75 { p.orange } else { p.accent };
                        ui.painter().rect_filled(Rect::from_min_size(r.min, vec2(r.width() * frac, r.height())), 5.0, c);
                    });
                });
                separator(ui);
            }
            ui.horizontal(|ui| {
                ui.label("Un dossier");
                ui.add(egui::TextEdit::singleline(&mut self.disk_root).desired_width(ui.available_width() - 120.0).margin(vec2(12.0, 8.0)));
                if !busy && pill(ui, "Analyser", Kind::Glass).clicked() {
                    *act = Some(Act::Analyze(self.disk_root.clone()));
                }
            });
        });

        if let Some(prog) = &self.disk_prog {
            card(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.spinner();
                    ui.label(bold(
                        format!("Analyse… {} fichiers · {}", prog.files.load(Ordering::Relaxed), human(prog.bytes.load(Ordering::Relaxed))),
                        14.5,
                    ));
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if pill(ui, "Arrêter", Kind::Glass).clicked() {
                            *act = Some(Act::StopScan);
                        }
                    });
                });
            });
            ui.ctx().request_repaint_after(Duration::from_millis(200));
            return;
        }
        let Some(sc) = &self.disk_scan else { return };
        ui.add_space(10.0);
        let mut tabs = vec!["Dossiers", "Extensions"];
        tabs.extend(disk::KINDS);
        segmented(ui, "disk_tab", &mut self.disk_tab, &tabs, 102.0);
        ui.add_space(8.0);
        let cur = &sc.nodes[self.disk_cur.min(sc.nodes.len() - 1)];
        let total = sc.nodes[0].size.max(1);
        let bar = |ui: &mut Ui, frac: f32, w: f32| {
            let (r, _) = ui.allocate_exact_size(vec2(w, 9.0), Sense::hover());
            ui.painter().rect_filled(r, 4.5, p.track);
            ui.painter().rect_filled(Rect::from_min_size(r.min, vec2(r.width() * frac.clamp(0.0, 1.0), r.height())), 4.5, p.accent);
        };
        card(ui, |ui| match self.disk_tab {
            0 => {
                ui.horizontal(|ui| {
                    if self.disk_cur != 0 && pill(ui, "◀ Retour", Kind::Glass).clicked() {
                        *act = Some(Act::Nav(cur.parent));
                    }
                    ui.label(bold(sc.path(self.disk_cur).display().to_string(), 14.0));
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if pill(ui, "Explorateur", Kind::Glass).clicked() {
                            *act = Some(Act::Open(sc.path(self.disk_cur).display().to_string()));
                        }
                    });
                });
                // Sous-dossiers et fichiers mélangés, du plus gros au plus petit.
                let mut rows: Vec<(String, u64, Option<usize>)> = cur.children.iter().map(|&c| (sc.nodes[c].name.clone(), sc.nodes[c].size, Some(c))).collect();
                rows.extend(self.disk_files.iter().map(|e| (e.path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default(), e.size, None)));
                rows.sort_by_key(|r| std::cmp::Reverse(r.1));
                let here = cur.size.max(1);
                let w = ui.available_width();
                ui.horizontal_top(|ui| {
                    ui.vertical(|ui| {
                        ui.set_width(w * 0.62);
                        for (name, size, node) in rows.iter().take(300) {
                            separator(ui);
                            ui.horizontal(|ui| {
                                let icon = if node.is_some() { "📁" } else { "📄" };
                                let label = egui::Label::new(RichText::new(format!("{icon} {name}")).size(13.5)).truncate().sense(Sense::click());
                                let r = ui.allocate_ui_with_layout(vec2(w * 0.62 - 250.0, 20.0), Layout::left_to_right(Align::Center), |ui| {
                                    ui.set_min_width(w * 0.62 - 250.0);
                                    ui.add(label)
                                }).inner;
                                if let Some(n) = node
                                    && r.on_hover_cursor(CursorIcon::PointingHand).on_hover_text("Ouvrir ce dossier").clicked()
                                {
                                    *act = Some(Act::Nav(*n));
                                }
                                fixed(ui, 80.0, RichText::new(human(*size)).size(13.0));
                                bar(ui, *size as f32 / here as f32, 90.0);
                                ui.label(muted(format!("{:.0} %", *size as f32 * 100.0 / here as f32)));
                            });
                        }
                    });
                    ui.add_space(16.0);
                    ui.vertical(|ui| {
                        // Carte en blocs: les 30 plus gros éléments, un clic ouvre le dossier.
                        ui.set_width(w * 0.34);
                        let top: Vec<(String, u64)> = rows.iter().take(30).map(|r| (r.0.clone(), r.1)).collect();
                        if let Some(i) = treemap(ui, 360.0, &top, &|b| human(b))
                            && let Some(n) = rows[i].2
                        {
                            *act = Some(Act::Nav(n));
                        }
                        ui.add_space(6.0);
                        ui.label(muted("Plus le bloc est grand, plus il pèse. Cliquez un dossier pour y entrer."));
                    });
                });
            }
            1 => {
                for (ext, n, size) in sc.exts.iter().take(100) {
                    separator(ui);
                    ui.horizontal(|ui| {
                        fixed(ui, 200.0, RichText::new(if ext.is_empty() { "(sans extension)".to_string() } else { format!(".{ext}") }).size(13.5));
                        fixed(ui, 130.0, muted(format!("{n} fichier(s)")));
                        fixed(ui, 90.0, RichText::new(human(*size)).size(13.0));
                        bar(ui, *size as f32 / total as f32, 160.0);
                        ui.label(muted(format!("{:.1} %", *size as f32 * 100.0 / total as f32)));
                    });
                }
            }
            t => {
                let k = &sc.kinds[t - 2];
                ui.label(bold(format!("{} · {} fichier(s) · {}", disk::KINDS[t - 2], k.count, human(k.size)), 14.5));
                ui.label(muted(format!("Les {} plus gros.", k.top.len())));
                for e in &k.top {
                    separator(ui);
                    row(
                        ui,
                        &e.path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default(),
                        |ui| {
                            ui.label(muted(format!("{} · {}", human(e.size), e.path.parent().map(|d| d.display().to_string()).unwrap_or_default())));
                        },
                        |ui| {
                            if pill(ui, "Afficher", Kind::Glass).clicked() {
                                *act = Some(Act::Open(e.path.display().to_string()));
                            }
                        },
                    );
                }
            }
        });
        let r = &sc.nodes[0];
        let drive = self.drives.as_deref().unwrap_or_default().iter().find(|d| sc.root.as_os_str().eq_ignore_ascii_case(d.root.as_str()));
        ui.label(muted(format!(
            "{} analysés · {} fichiers · {} dossiers{}{}",
            human(r.size),
            r.files,
            r.dirs,
            drive.map(|d| format!(" · disque: {} utilisés, {} libres", human(d.total - d.free), human(d.free))).unwrap_or_default(),
            if sc.stopped { " · analyse arrêtée avant la fin" } else { "" }
        )));
    }

    pub(crate) fn page_disk(&mut self, ui: &mut Ui, act: &mut Option<Act>) {
        let tab = self.sub[Page::Disk as usize];
        let p = pal();
        let scanning = self.scanning.is_some();
        let size = |b: u64| if b >= 1 << 30 { format!("{:.1} Go", b as f64 / (1u64 << 30) as f64) } else { format!("{:.0} Mo", b as f64 / (1u64 << 20) as f64) };
        if tab == 0 {
        self.disk_space(ui, act);
        }

        if tab == 1 {
        section(ui, "Fichiers en double");
        card(ui, |ui| {
            row(
                ui,
                "Bureau, Documents, Téléchargements, Images, Vidéos, Musique",
                |ui| {
                    ui.label(muted("Fichiers de plus de 1 Mo au contenu identique. Le premier de chaque groupe est gardé, les copies cochées vont à la corbeille."));
                },
                |ui| {
                    if !scanning && pill(ui, "Rechercher", Kind::Primary).clicked() {
                        *act = Some(Act::FindDups);
                    }
                },
            );
            let Some(groups) = &mut self.dups else { return };
            if groups.is_empty() {
                ui.label(RichText::new("✔ Aucun doublon.").color(p.green));
                return;
            }
            let picked: Vec<PathBuf> = groups.iter().flat_map(|(_, f)| f.iter().filter(|x| x.1).map(|x| x.0.clone())).collect();
            let waste: u64 = groups.iter().map(|(s, f)| s * f.iter().filter(|x| x.1).count() as u64).sum();
            for (sz, files) in groups.iter_mut().take(40) {
                separator(ui);
                ui.label(bold(format!("{} × {}", files.len(), size(*sz)), 13.5));
                for (path, on) in files.iter_mut() {
                    ui.horizontal(|ui| {
                        ui.checkbox(on, "");
                        ui.label(muted(path.display().to_string()));
                    });
                }
            }
            separator(ui);
            ui.add_space(4.0);
            let n = picked.len();
            if ui.add_enabled_ui(n > 0, |ui| pill(ui, &format!("Mettre {n} fichier(s) à la corbeille ({})", size(waste)), Kind::Danger)).inner.clicked() {
                *act = Some(Act::Confirm(Confirm {
                    title: format!("Mettre {n} fichier(s) à la corbeille ?"),
                    body: "Ils restent récupérables depuis la corbeille tant qu'elle n'est pas vidée.".into(),
                    danger: true,
                    then: Box::new(Act::Trash(picked)),
                }));
            }
        });
        }

        if tab == 2 {
        section(ui, "Santé des disques");
        card(ui, |ui| {
            let Some(list) = &self.health else {
                row(ui, "État SMART", |ui| {
                    ui.label(muted("Santé, température, usure (SSD) et heures de fonctionnement."));
                }, |ui| {
                    if pill(ui, "Vérifier", Kind::Primary).clicked() {
                        *act = Some(Act::Health);
                    }
                });
                return;
            };
            if list.is_empty() {
                ui.horizontal(|ui| {
                    ui.spinner();
                    ui.label(muted("Lecture…"));
                });
            }
            for (i, d) in list.iter().enumerate() {
                if i > 0 {
                    separator(ui);
                }
                let ok = d.status.eq_ignore_ascii_case("healthy");
                row(
                    ui,
                    &format!("{} · {} Go", d.name, d.size_gb),
                    |ui| {
                        let mut parts = vec![d.media.clone()];
                        parts.extend(d.temp.map(|t| format!("{t} °C")));
                        parts.extend(d.wear.map(|w| format!("usure {w} %")));
                        parts.extend(d.hours.map(|h| format!("{h} h de fonctionnement")));
                        ui.label(muted(parts.into_iter().filter(|x| !x.is_empty()).collect::<Vec<_>>().join(" · ")));
                    },
                    |ui| {
                        ui.label(RichText::new(if ok { "✔ Bon état" } else { "⚠ À surveiller" }).color(if ok { p.green } else { p.orange }));
                    },
                );
            }
        });
        }
    }

    pub(crate) fn page_tools(&mut self, ui: &mut Ui, act: &mut Option<Act>) {
        match self.sub[Page::Tools as usize] {
            0 => tool_list(ui, act, 0),
            1 => tool_list(ui, act, 1),
            2 => self.pc_card(ui),
            3 => self.hosts_card(ui, act),
            _ => {
                card(ui, |ui| {
                    ui.label(muted("Ouvre directement les anciens panneaux de configuration de Windows."));
                    ui.add_space(4.0);
                    ui.horizontal_wrapped(|ui| {
                        for (name, cmd) in PANELS {
                            if chip(ui, name, false) {
                                open_panel(cmd);
                            }
                        }
                    });
                });
            }
        }
    }

    pub(crate) fn page_monitor(&mut self, ui: &mut Ui, act: &mut Option<Act>) {
        if self.sub[Page::Monitor as usize] == 1 {
            return self.monitor_procs(ui, act);
        }
        self.procs_view = None; // arrête la lecture des processus hors de l'onglet
        let p = pal();
        let (mon, last) = self.mon.get_or_insert_with(|| (perf::Monitor::named("optirust-moniteur"), Instant::now() - Duration::from_secs(2)));
        if last.elapsed() >= Duration::from_secs(1) {
            *last = Instant::now();
            self.mon_hist.push(mon.sample());
            let n = self.mon_hist.len().saturating_sub(900);
            self.mon_hist.drain(..n);
        }
        if self.cores.is_none()
            && let Ok(sys) = sysinfo::System::new()
        {
            self.cores = Some((sys, Instant::now() - Duration::from_secs(2)));
        }
        if let Some((sys, at)) = &mut self.cores
            && at.elapsed() >= Duration::from_secs(1)
        {
            *at = Instant::now();
            sys.refresh_cpu_usage();
        }
        if self.boots.is_none() {
            self.lazy("boots", || Msg::Boots(extra::boot_times()));
        }
        ui.ctx().request_repaint_after(Duration::from_secs(1));
        let h = &self.mon_hist;
        let Some(s) = h.last() else { return };
        let series = |f: &dyn Fn(&Sample) -> Option<f32>| h.iter().filter_map(f).collect::<Vec<f32>>();
        let top = |v: &[f32], min: f32| v.iter().copied().fold(min, f32::max) * 1.2;
        let opt = |v: Option<f32>, unit: &str| v.map_or("—".to_string(), |x| format!("{x:.0} {unit}"));
        let (vram, ping) = (series(&|x| x.vram_gb.map(|v| v as f32)), series(&|x| x.ping_ms.map(|v| v as f32)));
        let ram_pct = (s.ram_used_gb / s.ram_total_gb.max(0.1) * 100.0) as f32;
        // (titre, valeur, série, maximum, couleur, unité au survol)
        let tiles = [
            ("Processeur", format!("{:.0} %", s.cpu), series(&|x| Some(x.cpu)), 100.0, p.accent, " %"),
            ("Carte graphique", opt(s.gpu, "%"), series(&|x| x.gpu), 100.0, p.green, " %"),
            (
                "Mémoire",
                format!("{:.1} / {:.0} Go", s.ram_used_gb, s.ram_total_gb),
                series(&|x| Some((x.ram_used_gb / x.ram_total_gb.max(0.1) * 100.0) as f32)),
                100.0,
                Color32::from_rgb(175, 82, 222),
                " %",
            ),
            ("Mémoire vidéo", s.vram_gb.map_or("—".into(), |v| format!("{v:.1} Go")), vram.clone(), top(&vram, 1.0), Color32::from_rgb(90, 200, 250), " Go"),
            ("Température GPU", opt(s.gpu_temp, "°C"), series(&|x| x.gpu_temp), 100.0, p.orange, " °C"),
            ("Température processeur", opt(s.cpu_temp, "°C"), series(&|x| x.cpu_temp), 100.0, p.red, " °C"),
            ("Ping", s.ping_ms.map_or("—".into(), |v| format!("{v:.0} ms")), ping.clone(), top(&ping, 20.0), Color32::from_rgb(48, 176, 199), " ms"),
        ];
        ui.horizontal(|ui| {
            ui.label(muted("Période"));
            segmented(ui, "mon_window", &mut self.mon_window, &["1 min", "5 min", "15 min"], 70.0);
        });
        ui.add_space(8.0);
        let window = [60, 300, 900][self.mon_window.min(2)];
        ui.columns(2, |cols| {
            for (i, (title, value, v, max, color, unit)) in tiles.iter().enumerate() {
                let ui = &mut cols[i % 2];
                card(ui, |ui| {
                    ui.horizontal(|ui| {
                        ui.label(bold(*title, 14.5));
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| ui.label(bold(value, 17.0).color(*color)));
                    });
                    ui.add_space(6.0);
                    let decimals = if *unit == " Go" { 1 } else { 0 };
                    area_chart(ui, 78.0, v, *max, window, *color, &|x| format!("{x:.decimals$}{unit}"));
                });
                ui.add_space(12.0);
            }
        });
        if let Some((sys, _)) = &self.cores {
            let loads: Vec<f32> = sys.cpus().iter().map(|c| c.usage()).collect();
            if !loads.is_empty() {
                section(ui, "Charge par cœur");
                card(ui, |ui| {
                    ui.label(muted(format!("{} cœurs logiques. Un cœur toujours rouge pendant un jeu: le jeu est limité par le processeur.", loads.len())));
                    ui.add_space(8.0);
                    heat_grid(ui, &loads);
                });
            }
        }
        section(ui, "Votre PC en 3D");
        card(ui, |ui| {
            ui.label(muted("Chaque composant prend la couleur de sa charge: vert au repos, orange puis rouge quand il travaille."));
            ui.add_space(6.0);
            let gpu_load = s.gpu.unwrap_or(0.0);
            let temp = |t: Option<f32>| t.map_or(String::new(), |t| format!(" · {t:.0} °C"));
            let mut blocks = vec![
                Block { pos: [0.0, -6.0, 0.0], size: [260.0, 6.0, 190.0], color: Color32::from_rgb(38, 56, 50), label: None },
                Block { pos: [-50.0, 0.0, -30.0], size: [48.0, 8.0, 48.0], color: load_color(s.cpu), label: Some(format!("Processeur {:.0} %{}", s.cpu, temp(s.cpu_temp))) },
                Block {
                    pos: [10.0, 0.0, 50.0],
                    size: [180.0, 26.0, 46.0],
                    color: load_color(gpu_load),
                    label: Some(format!("Carte graphique {}{}", opt(s.gpu, "%"), temp(s.gpu_temp))),
                },
                Block { pos: [-100.0, 0.0, 55.0], size: [36.0, 4.0, 24.0], color: shade(p.accent, 0.9), label: Some("SSD".into()) },
            ];
            for k in 0..4 {
                let label = (k == 0).then(|| format!("Mémoire {:.1} / {:.0} Go", s.ram_used_gb, s.ram_total_gb));
                blocks.push(Block { pos: [30.0 + k as f32 * 11.0, 0.0, -30.0], size: [5.0, 34.0, 84.0], color: load_color(ram_pct), label });
            }
            scene_3d(ui, 300.0, &blocks);
        });
        if let Some(boots) = self.boots.as_ref().filter(|b| !b.is_empty()) {
            section(ui, "Démarrages de Windows");
            card(ui, |ui| {
                let last = boots.last().map_or(0.0, |b| b.1);
                ui.label(muted(format!("Durée des {} derniers démarrages. Dernier: {last:.0} s. Moins de 30 s, c'est rapide.", boots.len())));
                ui.add_space(8.0);
                let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), 150.0), Sense::hover());
                let max = boots.iter().map(|b| b.1).fold(30.0, f32::max) * 1.15;
                let bw = r.width() / boots.len() as f32;
                for (i, (date, secs)) in boots.iter().enumerate() {
                    let shown = count_up(ui, ("boot", i), *secs, 0.8);
                    let hh = (r.height() - 34.0) * shown / max;
                    let x = r.left() + i as f32 * bw + bw * 0.2;
                    let bar = Rect::from_min_max(pos2(x, r.bottom() - 18.0 - hh), pos2(x + bw * 0.6, r.bottom() - 18.0));
                    let c = if *secs < 30.0 { p.green } else if *secs < 60.0 { p.orange } else { p.red };
                    ui.painter().rect_filled(bar, 6.0, c);
                    ui.painter().text(bar.center_top() - vec2(0.0, 4.0), Align2::CENTER_BOTTOM, format!("{shown:.0} s"), FontId::proportional(11.5), p.text);
                    ui.painter().text(pos2(bar.center().x, r.bottom()), Align2::CENTER_BOTTOM, date, FontId::proportional(11.0), p.text2);
                }
            });
        }
        ui.add_space(8.0);
        ui.label(muted("Mesure chaque seconde, gardée 15 minutes. Températures: selon ce que le PC expose (certains processeurs n'en donnent pas)."));
    }

    pub(crate) fn page_backups(&mut self, ui: &mut Ui, act: &mut Option<Act>) {
        let tab = self.sub[Page::Backups as usize];
        let ids = backup_ids(&self.backup);
        if tab == 0 {
        card(ui, |ui| {
            ui.horizontal(|ui| {
                ui.vertical(|ui| {
                    ui.label(bold(format!("{} réglage(s) modifié(s)", ids.len()), 16.0));
                    ui.label(muted(backup_path().display().to_string()));
                });
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if ui.add_enabled_ui(!ids.is_empty(), |ui| pill(ui, "Tout restaurer", Kind::Primary)).inner.clicked() {
                        *act = Some(confirm_restore_all());
                    }
                });
            });
        });
        if !ids.is_empty() {
            section(ui, "Éléments sauvegardés");
            card(ui, |ui| {
                for (i, (id, n)) in ids.iter().enumerate() {
                    if i > 0 {
                        separator(ui);
                    }
                    let name = match self.rows.iter().find(|r| &r.id == id) {
                        Some(r) => r.name.clone(),
                        None if id.starts_with("JEU-") => format!("Jeu: {}", &id[4..]),
                        None if id == "DNS-01" => "Serveur DNS personnalisé".into(),
                        None => id.clone(),
                    };
                    row(
                        ui,
                        &name,
                        |ui| {
                            ui.label(muted(format!("{id} · {n} valeur(s)")));
                        },
                        |ui| {
                            if pill(ui, "Restaurer", Kind::Glass).clicked() {
                                *act = Some(Act::Restore(vec![id.clone()]));
                            }
                        },
                    );
                }
            });
        }
        }
    match tab { 1 => self.backup_points(ui, act), 2 => tool_list(ui, act, 3), _ => {} }
    }

    pub(crate) fn page_log(&mut self, ui: &mut Ui) {
        ui.label(muted(data_dir().join("log.txt").display().to_string()));
        card(ui, |ui| {
            let text = self.log.lock().unwrap_or_else(|e| e.into_inner()).clone();
            egui::ScrollArea::vertical().max_height(ui.available_height().max(420.0)).stick_to_bottom(true).show(ui, |ui| {
                ui.set_width(ui.available_width());
                if text.is_empty() {
                    ui.label(muted("Aucune opération pour le moment."));
                }
                ui.label(RichText::new(text).monospace().size(12.0));
            });
        });
    }
}

// ---------- Onglets ajoutés en 0.9 ----------
impl App {
    pub(crate) fn net_ping(&mut self, ui: &mut Ui, act: &mut Option<Act>) {
        let p = pal();
        let max = self.ping.iter().filter_map(|v| v.flatten()).map(|x| x.0).fold(1.0_f64, f64::max);
        card(ui, |ui| {
            ui.horizontal(|ui| {
                ui.vertical(|ui| {
                    ui.label(bold("Latence vers les services de jeu", 16.0));
                    ui.label(muted("Temps de connexion depuis ce PC (meilleur de 5) et gigue. Au-delà de 60 ms ou 10 ms de gigue, la connexion est en cause."));
                });
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if pill(ui, "Lancer le test", Kind::Primary).clicked() {
                        *act = Some(Act::PingTest);
                    }
                    if toggle(ui, self.ping_auto.is_some()).clicked() {
                        self.ping_auto = if self.ping_auto.is_some() { None } else { Some(Instant::now() - Duration::from_secs(60)) };
                    }
                    ui.label(muted("Mesure continue"));
                });
            });
            // Mesure continue: un test toutes les 15 s tant que l'onglet est ouvert.
            if let Some(at) = &mut self.ping_auto {
                if at.elapsed() >= Duration::from_secs(15) {
                    *at = Instant::now();
                    *act = Some(Act::PingTest);
                }
                ui.ctx().request_repaint_after(Duration::from_secs(1));
            }
            for (i, (name, _)) in extra::GAME_HOSTS.iter().enumerate() {
                separator(ui);
                ui.horizontal(|ui| {
                    ui.set_min_height(36.0);
                    fixed(ui, 130.0, RichText::new(*name).size(14.0));
                    let (rect, _) = ui.allocate_exact_size(vec2(220.0, 8.0), Sense::hover());
                    ui.painter().rect_filled(rect, 4.0, p.track);
                    let txt = match self.ping[i] {
                        Some(Some((ms, jit))) => {
                            let c = if ms < 30.0 { p.green } else if ms < 60.0 { p.orange } else { p.red };
                            ui.painter().rect_filled(Rect::from_min_size(rect.min, vec2((rect.width() * (ms / max) as f32).max(8.0), 8.0)), 4.0, c);
                            format!("{ms:.0} ms · gigue {jit:.1} ms")
                        }
                        Some(None) => "injoignable".into(),
                        None => "—".into(),
                    };
                    ui.label(RichText::new(txt).size(13.0));
                    // Courbe des derniers tests (la plus récente à droite).
                    let hist = &self.ping_hist[i];
                    if hist.len() > 1 {
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            let (r, resp) = ui.allocate_exact_size(vec2(160.0, 26.0), Sense::hover());
                            let hi = hist.iter().copied().fold(1.0, f64::max) * 1.15;
                            let pts: Vec<Pos2> = hist
                                .iter()
                                .enumerate()
                                .map(|(j, v)| pos2(r.left() + r.width() * j as f32 / (hist.len() - 1) as f32, r.bottom() - r.height() * (*v / hi) as f32))
                                .collect();
                            ui.painter().add(Shape::line(pts, Stroke::new(1.5, p.accent)));
                            let (lo, hi) = hist.iter().fold((f64::MAX, 0.0_f64), |(a, b), v| (a.min(*v), b.max(*v)));
                            resp.on_hover_text(format!("{} tests · de {lo:.0} à {hi:.0} ms", hist.len()));
                        });
                    }
                });
            }
        });
    }

    pub(crate) fn net_wifi(&mut self, ui: &mut Ui) {
        if self.wifi.is_none() {
            self.lazy("wifi", || Msg::Wifi(extra::wifi()));
        }
        card(ui, |ui| {
            ui.label(muted("Réseaux Wi-Fi enregistrés sur ce PC et leur mot de passe, pour connecter un autre appareil."));
            let list = self.wifi.clone().unwrap_or_default();
            if list.is_empty() {
                ui.label(muted(if self.loading.contains("wifi") { "Lecture…" } else { "Aucun réseau Wi-Fi enregistré." }));
            }
            for (i, (name, key)) in list.iter().enumerate() {
                separator(ui);
                let shown = self.wifi_shown.contains(&i);
                row(
                    ui,
                    name,
                    |ui| {
                        ui.label(match key {
                            None => muted("Réseau ouvert ou mot de passe illisible"),
                            Some(k) if shown => RichText::new(k).monospace(),
                            Some(_) => muted("••••••••"),
                        });
                    },
                    |ui| {
                        if let Some(k) = key {
                            if pill(ui, "Copier", Kind::Glass).clicked() {
                                ui.ctx().copy_text(k.clone());
                                self.notify(format!("Mot de passe de {name} copié."));
                            }
                            if pill(ui, if shown { "Masquer" } else { "Afficher" }, Kind::Glass).clicked() {
                                if shown { self.wifi_shown.retain(|x| *x != i) } else { self.wifi_shown.push(i) }
                            }
                        }
                    },
                );
            }
        });
    }

    pub(crate) fn apps_upgrades(&mut self, ui: &mut Ui, act: &mut Option<Act>) {
        if self.upgrades.is_none() {
            self.lazy("upgrades", || Msg::Upgrades(extra::upgrades()));
        }
        let list = self.upgrades.clone().unwrap_or_default();
        card(ui, |ui| {
            row(
                ui,
                "Mises à jour des applications",
                |ui| {
                    ui.label(muted(if self.loading.contains("upgrades") {
                        "Recherche avec winget…".to_string()
                    } else {
                        format!("{} mise(s) à jour disponible(s). Des logiciels à jour corrigent aussi des failles de sécurité.", list.len())
                    }));
                },
                |ui| {
                    if !list.is_empty() && pill(ui, "Tout mettre à jour", Kind::Primary).clicked() {
                        *act = Some(Act::Upgrade(None));
                    }
                    if pill(ui, "Actualiser", Kind::Glass).clicked() {
                        self.upgrades = None;
                    }
                },
            );
            for u in &list {
                separator(ui);
                row(
                    ui,
                    &u.name,
                    |ui| {
                        ui.label(muted(format!("{} · {} → {}", u.id, u.current, u.available)));
                    },
                    |ui| {
                        if pill(ui, "Mettre à jour", Kind::Glass).clicked() {
                            *act = Some(Act::Upgrade(Some(u.id.clone())));
                        }
                    },
                );
            }
        });
    }

    pub(crate) fn apps_services(&mut self, ui: &mut Ui, act: &mut Option<Act>) {
        let p = pal();
        if self.services.is_none() {
            self.lazy("services", || Msg::Services(extra::services()));
        }
        let changed: Vec<String> = backup_ids(&self.backup).into_iter().map(|x| x.0).filter(|i| i.starts_with("SRV-")).collect();
        card(ui, |ui| {
            ui.label(muted("Type de démarrage de chaque service. Les services essentiels de Windows (sécurité, mises à jour, réseau, son…) sont verrouillés. Chaque changement s'annule avec « Rétablir »."));
            ui.add_space(4.0);
            ui.add(egui::TextEdit::singleline(&mut self.svc_q).hint_text("🔍  Filtrer les services").desired_width(280.0));
            let q = self.svc_q.to_lowercase();
            let list = self.services.clone().unwrap_or_default();
            if list.is_empty() {
                ui.label(muted(if self.loading.contains("services") { "Lecture des services…" } else { "Aucun service trouvé." }));
            }
            for sv in list.iter().filter(|s| q.is_empty() || s.display.to_lowercase().contains(&q) || s.name.to_lowercase().contains(&q)).take(80) {
                separator(ui);
                let locked = extra::protected(sv);
                let id = format!("SRV-{}", sv.name);
                row(
                    ui,
                    &sv.display,
                    |ui| {
                        ui.horizontal(|ui| {
                            ui.label(muted(&sv.name));
                            ui.label(RichText::new(if sv.running { "en cours" } else { "arrêté" }).size(12.0).color(if sv.running { p.green } else { p.text2 }));
                            if locked {
                                ui.label(muted("🔒 verrouillé"));
                            }
                        });
                    },
                    |ui| {
                        if changed.contains(&id) && pill(ui, "Rétablir", Kind::Glass).clicked() {
                            *act = Some(Act::Restore(vec![id.clone()]));
                        }
                        ui.add_enabled_ui(!locked, |ui| {
                            for (start, label) in [(4, "Désactivé"), (3, "Manuel"), (2, "Auto")] {
                                if chip(ui, label, sv.start == start) && sv.start != start {
                                    *act = Some(Act::Service(sv.name.clone(), start));
                                }
                            }
                        });
                    },
                );
            }
        });
    }

    pub(crate) fn monitor_procs(&mut self, ui: &mut Ui, act: &mut Option<Act>) {
        if self.procs_view.is_none() {
            let Ok(sys) = sysinfo::System::new() else {
                card(ui, |ui| ui.label(muted("Liste des processus indisponible.")));
                return;
            };
            self.procs_view = Some((sys, Instant::now() - Duration::from_secs(5)));
        }
        let Some((sys, at)) = &mut self.procs_view else { return };
        if at.elapsed() >= Duration::from_secs(2) {
            *at = Instant::now();
            sys.refresh_processes(sysinfo::ProcessesToUpdate::All, true);
        }
        ui.ctx().request_repaint_after(Duration::from_secs(2));
        let cores = std::thread::available_parallelism().map_or(1, |n| n.get()) as f32;
        let mut list: Vec<(u32, String, f32, u64)> =
            sys.processes().values().map(|p| (p.pid().as_u32(), p.name().to_string_lossy().into_owned(), p.cpu_usage() / cores, p.memory())).collect();
        if self.proc_sort_ram { list.sort_by_key(|p| std::cmp::Reverse(p.3)) } else { list.sort_by(|a, b| b.2.total_cmp(&a.2)) }
        card(ui, |ui| {
            ui.horizontal(|ui| {
                ui.label(muted("Trier par"));
                if chip(ui, "Processeur", !self.proc_sort_ram) {
                    self.proc_sort_ram = false;
                }
                if chip(ui, "Mémoire", self.proc_sort_ram) {
                    self.proc_sort_ram = true;
                }
            });
            for (pid, name, cpu, mem) in list.into_iter().take(25) {
                separator(ui);
                ui.horizontal(|ui| {
                    ui.set_min_height(30.0);
                    fixed(ui, 260.0, RichText::new(&name).size(13.5));
                    fixed(ui, 90.0, muted(format!("{cpu:.1} %")));
                    fixed(ui, 110.0, muted(human(mem)));
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if !critical_process(&name, pid) && pill(ui, "Fermer", Kind::Glass).clicked() {
                            *act = Some(Act::Confirm(Confirm {
                                title: format!("Fermer {name} ?"),
                                body: "Le programme est arrêté immédiatement: le travail non enregistré est perdu.".into(),
                                danger: true,
                                then: Box::new(Act::Kill(pid)),
                            }));
                        }
                    });
                });
            }
        });
    }

    pub(crate) fn pc_card(&mut self, ui: &mut Ui) {
        if self.pcinfo.is_none() {
            self.lazy("pcinfo", || Msg::PcInfo(extra::pc_info()));
        }
        let info = self.pcinfo.clone().unwrap_or_default();
        card(ui, |ui| {
            row(
                ui,
                "Fiche du PC",
                |ui| {
                    ui.label(muted(if info.is_empty() { "Lecture du matériel…" } else { "À copier pour un forum, un vendeur ou le service après-vente." }));
                },
                |ui| {
                    if !info.is_empty() && pill(ui, "Copier", Kind::Primary).clicked() {
                        let text: String = info.iter().map(|(k, v)| format!("{}: {v}\n", k.trim())).collect();
                        ui.ctx().copy_text(text);
                        self.notify("Fiche du PC copiée.");
                    }
                },
            );
            for (k, v) in &info {
                separator(ui);
                ui.horizontal(|ui| {
                    ui.set_min_height(28.0);
                    fixed(ui, 160.0, muted(k.as_str()));
                    ui.label(RichText::new(v).size(13.5));
                });
            }
        });
    }

    pub(crate) fn hosts_card(&mut self, ui: &mut Ui, act: &mut Option<Act>) {
        let on = *self.hosts_on.get_or_insert_with(extra::hosts_blocked);
        card(ui, |ui| {
            row(
                ui,
                "Bloquer les régies publicitaires",
                |ui| {
                    ui.label(muted(format!(
                        "Ajoute {} régies et traceurs au fichier hosts de Windows: valable pour tous les navigateurs et applications. Certains liens « sponsorisés » ne s'ouvriront plus. Désactiver retire uniquement ces lignes.",
                        extra::AD_HOSTS.len()
                    )));
                },
                |ui| {
                    if toggle(ui, on).clicked() {
                        *act = Some(Act::Hosts(!on));
                    }
                },
            );
            separator(ui);
            ui.label(muted(format!("Fichier: {} (copie d'origine: hosts.optirust.bak)", extra::hosts_path().display())));
        });
    }

    pub(crate) fn backup_points(&mut self, ui: &mut Ui, act: &mut Option<Act>) {
        if self.rpoints.is_none() {
            self.lazy("rpoints", || Msg::RestorePoints(extra::restore_points()));
        }
        let list = self.rpoints.clone().unwrap_or_default();
        card(ui, |ui| {
            row(
                ui,
                "Points de restauration Windows",
                |ui| {
                    ui.label(muted("Un point de restauration remet Windows (registre, pilotes, programmes) dans un état précédent. Vos fichiers ne sont pas touchés."));
                },
                |ui| {
                    if pill(ui, "Restaurer…", Kind::Glass).clicked() {
                        open_panel("rstrui.exe");
                    }
                    if pill(ui, "Créer", Kind::Primary).clicked() {
                        *act = Some(Act::RestorePoint);
                    }
                },
            );
            if list.is_empty() {
                separator(ui);
                ui.label(muted(if self.loading.contains("rpoints") { "Lecture…" } else { "Aucun point de restauration (protection du système peut-être désactivée)." }));
            }
            for (d, t) in &list {
                separator(ui);
                ui.horizontal(|ui| {
                    ui.set_min_height(28.0);
                    fixed(ui, 150.0, muted(t.as_str()));
                    ui.label(d);
                });
            }
            separator(ui);
            ui.label(muted(
                "En cas de problème au démarrage: Paramètres > Système > Récupération > Démarrage avancé > Dépannage > Restauration du système.",
            ));
        });
    }
}
