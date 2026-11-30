//! Every word the window shows, in one table, in the fifteen languages of the style
//! (`docs/references/trillion3d-interface.md`, §6.1): French, English, German, Spanish, Hindi,
//! Indonesian, Italian, Japanese, Korean, Portuguese, Russian, Turkish, Vietnamese, Chinese and
//! Arabic. Nothing the window draws is written anywhere else: the painting asks this table by a
//! [`Label`], in the [`Language`] a setting chose (`--language`; by default the language of the
//! system).
//!
//! A word with a number in it holds `{}` where the number goes ([`fill`]).

use std::fmt::Write as _;

/// A language of the window.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Language {
    French,
    English,
    German,
    Spanish,
    Hindi,
    Indonesian,
    Italian,
    Japanese,
    Korean,
    Portuguese,
    Russian,
    Turkish,
    Vietnamese,
    Chinese,
    Arabic,
}

/// The languages, in the order of the columns of the table, and their codes.
const LANGUAGES: [(Language, &str); 15] = [
    (Language::French, "fr"),
    (Language::English, "en"),
    (Language::German, "de"),
    (Language::Spanish, "es"),
    (Language::Hindi, "hi"),
    (Language::Indonesian, "id"),
    (Language::Italian, "it"),
    (Language::Japanese, "ja"),
    (Language::Korean, "ko"),
    (Language::Portuguese, "pt"),
    (Language::Russian, "ru"),
    (Language::Turkish, "tr"),
    (Language::Vietnamese, "vi"),
    (Language::Chinese, "zh"),
    (Language::Arabic, "ar"),
];

/// The language when the system says none the table has.
const FALLBACK: Language = Language::English;

/// The variables of the environment that name the language of the system, in the order read.
const LANGUAGE_VARIABLES: [&str; 3] = ["LC_ALL", "LC_MESSAGES", "LANG"];

impl Language {
    /// The language of `code` (`fr`, `fr_FR.UTF-8`, `fr-FR`…), if the table has it.
    pub(crate) fn from_code(code: &str) -> Option<Self> {
        let head = code
            .split(['_', '-', '.', '@'])
            .next()
            .unwrap_or_default()
            .to_ascii_lowercase();
        LANGUAGES
            .iter()
            .find(|(_, known)| *known == head)
            .map(|(language, _)| *language)
    }

    /// The language of the system: the variables of the environment, else the language the
    /// system's preferences name; English when neither names one the table has. Read once, at the
    /// opening.
    pub(crate) fn of_system() -> Self {
        let from_environment = LANGUAGE_VARIABLES.iter().find_map(|name| {
            std::env::var(name)
                .ok()
                .filter(|value| !value.is_empty() && value != "C" && value != "POSIX")
                .and_then(|value| Self::from_code(&value))
        });
        from_environment
            .or_else(preferred_by_the_system)
            .unwrap_or(FALLBACK)
    }

    /// Its column in the table.
    fn column(self) -> usize {
        LANGUAGES
            .iter()
            .position(|(language, _)| *language == self)
            .unwrap_or_default()
    }

    /// Its code.
    #[cfg(test)]
    pub(crate) fn code(self) -> &'static str {
        LANGUAGES[self.column()].1
    }

    /// The sign that parts the whole of a number from its decimals.
    pub(crate) fn decimal_sign(self) -> char {
        match self {
            Self::French
            | Self::German
            | Self::Spanish
            | Self::Indonesian
            | Self::Italian
            | Self::Portuguese
            | Self::Russian
            | Self::Turkish
            | Self::Vietnamese => ',',
            _ => '.',
        }
    }
}

/// The language the preferences of macOS name first, read by the tool of the system that reads
/// them (once, at the opening).
fn preferred_by_the_system() -> Option<Language> {
    let output = std::process::Command::new("/usr/bin/defaults")
        .args(["read", "-g", "AppleLocale"])
        .output()
        .ok()?;
    Language::from_code(String::from_utf8_lossy(&output.stdout).trim())
}

/// Writes `value` with `places` decimals into `out`, with the decimal sign of `language`. In the
/// room of `out`: no allocation once it is large enough.
pub(crate) fn decimal(out: &mut String, value: f64, places: usize, language: Language) {
    let start = out.len();
    let _ = write!(out, "{value:.places$}");
    let sign = language.decimal_sign();
    if sign != '.'
        && let Some(dot) = out[start..].find('.')
    {
        out.replace_range(start + dot..start + dot + 1, sign.encode_utf8(&mut [0; 4]));
    }
}

/// Writes `template` into `out`, each `{}` in it replaced by the next of `values`. No allocation
/// once `out` is large enough.
pub(crate) fn fill(out: &mut String, template: &str, values: &[&str]) {
    let mut values = values.iter();
    let mut parts = template.split("{}");
    if let Some(first) = parts.next() {
        out.push_str(first);
    }
    for part in parts {
        out.push_str(values.next().copied().unwrap_or_default());
        out.push_str(part);
    }
}

/// A word, or a phrase, of the window.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Label {
    Brand,
    // The bar of menus.
    MenuFile,
    MenuEdit,
    MenuActor,
    MenuWindow,
    MenuTools,
    MenuBuild,
    MenuHelp,
    // The rows of the menus that the engine cannot do yet.
    NewScene,
    OpenProject,
    Save,
    ExportGame,
    CheckScripts,
    Shortcuts,
    Licences,
    About,
    Lights,
    // The commands.
    Quit,
    Undo,
    Redo,
    Delete,
    ChooseNone,
    NextColour,
    NewCube,
    MoreCubes,
    FewerCubes,
    ToolSelect,
    ToolMove,
    ToolRotate,
    ToolScale,
    CameraBack,
    CameraCloser,
    CameraFarther,
    TurnLeft,
    TurnRight,
    TurnUp,
    TurnDown,
    PauseWorld,
    MoveAlong,
    ToggleShown,
    Fullscreen,
    ChooseEntity,
    ChooseFolder,
    SortFolders,
    // The readout of the engine in the header.
    PerSecond,
    Milliseconds,
    AtRest,
    // The panels.
    PanelPlace,
    PanelOutline,
    PanelDetails,
    PanelFiles,
    PanelLog,
    Search,
    Category,
    NotYet,
    // The panel that places.
    GroupBasic,
    GroupLights,
    PlaceGroup,
    PlaceGroupHelp,
    PlaceStart,
    PlaceStartHelp,
    PlaceCamera,
    PlaceCameraHelp,
    PlaceArm,
    PlaceArmHelp,
    PlaceCapsule,
    PlaceCapsuleHelp,
    PlaceTrigger,
    PlaceTriggerHelp,
    PlaceCube,
    PlaceCubeHelp,
    PlaceSphere,
    PlaceSphereHelp,
    PlacePoint,
    PlacePointHelp,
    PlaceSun,
    PlaceSunHelp,
    PlaceSpot,
    PlaceSpotHelp,
    // The tree of the scene.
    SceneOrder,
    SceneRoot,
    // The details.
    SectionScene,
    SectionBackground,
    SectionAtmosphere,
    SectionSun,
    SectionSkyLight,
    SectionFog,
    SectionClouds,
    SectionActor,
    SectionTransform,
    SectionLook,
    SectionMotion,
    FieldName,
    FieldFile,
    FieldActors,
    FieldLights,
    FieldBackground,
    FieldSky,
    FieldBackgroundColour,
    FieldShown,
    FieldPosition,
    FieldRotation,
    FieldScale,
    FieldColour,
    FieldVelocity,
    FieldKind,
    PhysicalSky,
    NoneChosen,
    // The kinds of actors.
    KindPlane,
    KindCube,
    KindSun,
    KindAmbient,
    KindCamera,
    // The view.
    ModeSelect,
    Oriented,
    Yaw,
    Pitch,
    Metres,
    // The files.
    MyLibrary,
    Collections,
    Favourites,
    SortAscending,
    SortDescending,
    ColumnName,
    ColumnType,
    ColumnSize,
    ColumnModified,
    Folder,
    Items,
    ItemOne,
    // The status bar.
    Browser,
    ActorsSelected,
    BridgeOff,
    // The log.
    ByKey,
    ByButton,
    ByMenu,
    ByMouse,
    Done,
    RefusedMost,
    RefusedMaking,
    RefusedNoneChosen,
    RefusedNothingToUndo,
    RefusedNothingToRedo,
    RefusedGone,
    RefusedNotMovable,
    LogEmpty,
}

impl Label {
    /// The words of this label in `language`.
    pub(crate) fn text(self, language: Language) -> &'static str {
        self.row()[language.column()]
    }

    /// The words of this label in every language, in the order of [`LANGUAGES`].
    #[rustfmt::skip]
    fn row(self) -> [&'static str; 15] {
        use Label as L;
        match self {
            L::Brand => ["Trillion3D"; 15],
            L::MenuFile => ["Fichier", "File", "Datei", "Archivo", "फ़ाइल", "Berkas", "File", "ファイル", "파일", "Arquivo", "Файл", "Dosya", "Tệp", "文件", "ملف"],
            L::MenuEdit => ["Édition", "Edit", "Bearbeiten", "Edición", "संपादन", "Sunting", "Modifica", "編集", "편집", "Editar", "Правка", "Düzen", "Sửa", "编辑", "تحرير"],
            L::MenuActor => ["Acteur", "Actor", "Akteur", "Actor", "एक्टर", "Aktor", "Attore", "アクター", "액터", "Ator", "Актор", "Aktör", "Tác nhân", "角色", "ممثل"],
            L::MenuWindow => ["Fenêtre", "Window", "Fenster", "Ventana", "विंडो", "Jendela", "Finestra", "ウインドウ", "창", "Janela", "Окно", "Pencere", "Cửa sổ", "窗口", "نافذة"],
            L::MenuTools => ["Outils", "Tools", "Werkzeuge", "Herramientas", "उपकरण", "Alat", "Strumenti", "ツール", "도구", "Ferramentas", "Инструменты", "Araçlar", "Công cụ", "工具", "أدوات"],
            L::MenuBuild => ["Construire", "Build", "Erstellen", "Compilar", "बिल्ड", "Bangun", "Compila", "ビルド", "빌드", "Compilar", "Сборка", "Derle", "Dựng", "构建", "بناء"],
            L::MenuHelp => ["Aide", "Help", "Hilfe", "Ayuda", "सहायता", "Bantuan", "Aiuto", "ヘルプ", "도움말", "Ajuda", "Справка", "Yardım", "Trợ giúp", "帮助", "مساعدة"],
            L::NewScene => ["Nouvelle scène", "New scene", "Neue Szene", "Nueva escena", "नया दृश्य", "Adegan baru", "Nuova scena", "新規シーン", "새 장면", "Nova cena", "Новая сцена", "Yeni sahne", "Cảnh mới", "新建场景", "مشهد جديد"],
            L::OpenProject => ["Ouvrir un projet…", "Open a project…", "Projekt öffnen…", "Abrir un proyecto…", "प्रोजेक्ट खोलें…", "Buka proyek…", "Apri un progetto…", "プロジェクトを開く…", "프로젝트 열기…", "Abrir um projeto…", "Открыть проект…", "Proje aç…", "Mở dự án…", "打开项目…", "فتح مشروع…"],
            L::Save => ["Enregistrer", "Save", "Speichern", "Guardar", "सहेजें", "Simpan", "Salva", "保存", "저장", "Salvar", "Сохранить", "Kaydet", "Lưu", "保存", "حفظ"],
            L::ExportGame => ["Exporter le jeu…", "Export the game…", "Spiel exportieren…", "Exportar el juego…", "गेम निर्यात करें…", "Ekspor gim…", "Esporta il gioco…", "ゲームを書き出す…", "게임 내보내기…", "Exportar o jogo…", "Экспорт игры…", "Oyunu dışa aktar…", "Xuất trò chơi…", "导出游戏…", "تصدير اللعبة…"],
            L::CheckScripts => ["Vérifier les scripts", "Check the scripts", "Skripte prüfen", "Comprobar los scripts", "स्क्रिप्ट जाँचें", "Periksa skrip", "Verifica gli script", "スクリプトを検査", "스크립트 검사", "Verificar os scripts", "Проверить скрипты", "Betikleri denetle", "Kiểm tra tập lệnh", "检查脚本", "فحص البرامج النصية"],
            L::Shortcuts => ["Raccourcis", "Shortcuts", "Tastenkürzel", "Atajos", "शॉर्टकट", "Pintasan", "Scorciatoie", "ショートカット", "단축키", "Atalhos", "Сочетания клавиш", "Kısayollar", "Phím tắt", "快捷键", "الاختصارات"],
            L::Licences => ["Licences", "Licences", "Lizenzen", "Licencias", "लाइसेंस", "Lisensi", "Licenze", "ライセンス", "라이선스", "Licenças", "Лицензии", "Lisanslar", "Giấy phép", "许可证", "التراخيص"],
            L::About => ["À propos", "About", "Über", "Acerca de", "परिचय", "Tentang", "Informazioni", "情報", "정보", "Sobre", "О программе", "Hakkında", "Giới thiệu", "关于", "حول"],
            L::Lights => ["Lumières", "Lights", "Lichter", "Luces", "प्रकाश", "Cahaya", "Luci", "ライト", "조명", "Luzes", "Свет", "Işıklar", "Ánh sáng", "灯光", "الأضواء"],
            L::Quit => ["Quitter", "Quit", "Beenden", "Salir", "बाहर निकलें", "Keluar", "Esci", "終了", "종료", "Sair", "Выйти", "Çık", "Thoát", "退出", "إنهاء"],
            L::Undo => ["Annuler", "Undo", "Rückgängig", "Deshacer", "पूर्ववत करें", "Urungkan", "Annulla", "取り消す", "실행 취소", "Desfazer", "Отменить", "Geri al", "Hoàn tác", "撤销", "تراجع"],
            L::Redo => ["Rétablir", "Redo", "Wiederholen", "Rehacer", "फिर से करें", "Ulangi", "Ripristina", "やり直す", "다시 실행", "Refazer", "Повторить", "Yinele", "Làm lại", "重做", "إعادة"],
            L::Delete => ["Supprimer", "Delete", "Löschen", "Eliminar", "हटाएँ", "Hapus", "Elimina", "削除", "삭제", "Excluir", "Удалить", "Sil", "Xóa", "删除", "حذف"],
            L::ChooseNone => ["Tout désélectionner", "Select none", "Auswahl aufheben", "Deseleccionar todo", "सब अचयनित करें", "Batalkan pilihan", "Deseleziona tutto", "選択を解除", "선택 해제", "Desmarcar tudo", "Снять выделение", "Seçimi kaldır", "Bỏ chọn tất cả", "取消选择", "إلغاء التحديد"],
            L::NextColour => ["Couleur suivante", "Next colour", "Nächste Farbe", "Color siguiente", "अगला रंग", "Warna berikutnya", "Colore successivo", "次の色", "다음 색", "Próxima cor", "Следующий цвет", "Sonraki renk", "Màu kế tiếp", "下一种颜色", "اللون التالي"],
            L::NewCube => ["Cube", "Cube", "Würfel", "Cubo", "घन", "Kubus", "Cubo", "立方体", "큐브", "Cubo", "Куб", "Küp", "Khối lập phương", "立方体", "مكعب"],
            L::MoreCubes => ["Nuée : dix fois plus de cubes", "Swarm: ten times more cubes", "Schwarm: zehnmal mehr Würfel", "Enjambre: diez veces más cubos", "झुंड: दस गुना अधिक घन", "Kawanan: sepuluh kali lebih banyak kubus", "Sciame: dieci volte più cubi", "群れ：立方体を10倍に", "무리: 큐브 10배", "Enxame: dez vezes mais cubos", "Рой: в десять раз больше кубов", "Sürü: on kat daha çok küp", "Bầy: gấp mười lần khối", "群：十倍的立方体", "سرب: عشرة أضعاف المكعبات"],
            L::FewerCubes => ["Nuée : dix fois moins de cubes", "Swarm: ten times fewer cubes", "Schwarm: zehnmal weniger Würfel", "Enjambre: diez veces menos cubos", "झुंड: दस गुना कम घन", "Kawanan: sepuluh kali lebih sedikit kubus", "Sciame: dieci volte meno cubi", "群れ：立方体を10分の1に", "무리: 큐브 1/10", "Enxame: dez vezes menos cubos", "Рой: в десять раз меньше кубов", "Sürü: on kat daha az küp", "Bầy: ít hơn mười lần khối", "群：十分之一的立方体", "سرب: عُشر المكعبات"],
            L::ToolSelect => ["Sélectionner", "Select", "Auswählen", "Seleccionar", "चुनें", "Pilih", "Seleziona", "選択", "선택", "Selecionar", "Выбрать", "Seç", "Chọn", "选择", "تحديد"],
            L::ToolMove => ["Déplacer", "Move", "Verschieben", "Mover", "खिसकाएँ", "Pindahkan", "Sposta", "移動", "이동", "Mover", "Переместить", "Taşı", "Di chuyển", "移动", "نقل"],
            L::ToolRotate => ["Pivoter", "Rotate", "Drehen", "Rotar", "घुमाएँ", "Putar", "Ruota", "回転", "회전", "Girar", "Повернуть", "Döndür", "Xoay", "旋转", "تدوير"],
            L::ToolScale => ["Mettre à l'échelle", "Scale", "Skalieren", "Escalar", "पैमाना बदलें", "Skala", "Scala", "拡大縮小", "크기 조절", "Escalar", "Масштабировать", "Ölçekle", "Co giãn", "缩放", "تحجيم"],
            L::CameraBack => ["Caméra au départ", "Camera back", "Kamera zurück", "Cámara al inicio", "कैमरा वापस", "Kamera kembali", "Camera all'inizio", "カメラを初期位置へ", "카메라 처음 위치", "Câmera ao início", "Камера в начало", "Kamerayı başa al", "Đưa máy quay về", "相机复位", "إعادة الكاميرا"],
            L::CameraCloser => ["Rapprocher la caméra", "Camera closer", "Kamera näher", "Acercar la cámara", "कैमरा पास", "Kamera mendekat", "Avvicina la camera", "カメラを近づける", "카메라 가까이", "Aproximar a câmera", "Приблизить камеру", "Kamerayı yaklaştır", "Đưa máy quay lại gần", "相机拉近", "تقريب الكاميرا"],
            L::CameraFarther => ["Éloigner la caméra", "Camera farther", "Kamera weiter", "Alejar la cámara", "कैमरा दूर", "Kamera menjauh", "Allontana la camera", "カメラを遠ざける", "카메라 멀리", "Afastar a câmera", "Отдалить камеру", "Kamerayı uzaklaştır", "Đưa máy quay ra xa", "相机拉远", "إبعاد الكاميرا"],
            L::TurnLeft => ["Tourner à gauche", "Turn left", "Nach links drehen", "Girar a la izquierda", "बाएँ घुमाएँ", "Putar ke kiri", "Gira a sinistra", "左に回す", "왼쪽으로 회전", "Girar à esquerda", "Повернуть влево", "Sola döndür", "Xoay trái", "向左转", "الدوران يسارًا"],
            L::TurnRight => ["Tourner à droite", "Turn right", "Nach rechts drehen", "Girar a la derecha", "दाएँ घुमाएँ", "Putar ke kanan", "Gira a destra", "右に回す", "오른쪽으로 회전", "Girar à direita", "Повернуть вправо", "Sağa döndür", "Xoay phải", "向右转", "الدوران يمينًا"],
            L::TurnUp => ["Lever la caméra", "Raise the camera", "Kamera heben", "Subir la cámara", "कैमरा ऊपर", "Naikkan kamera", "Alza la camera", "カメラを上げる", "카메라 올리기", "Subir a câmera", "Поднять камеру", "Kamerayı kaldır", "Nâng máy quay", "抬高相机", "رفع الكاميرا"],
            L::TurnDown => ["Baisser la caméra", "Lower the camera", "Kamera senken", "Bajar la cámara", "कैमरा नीचे", "Turunkan kamera", "Abbassa la camera", "カメラを下げる", "카메라 내리기", "Baixar a câmera", "Опустить камеру", "Kamerayı indir", "Hạ máy quay", "降低相机", "خفض الكاميرا"],
            L::PauseWorld => ["Mettre le monde en pause", "Pause the world", "Welt anhalten", "Pausar el mundo", "दुनिया रोकें", "Jeda dunia", "Metti in pausa il mondo", "ワールドを一時停止", "월드 일시 정지", "Pausar o mundo", "Приостановить мир", "Dünyayı duraklat", "Tạm dừng thế giới", "暂停世界", "إيقاف العالم مؤقتًا"],
            L::MoveAlong => ["Déplacer le long d'un axe", "Move along an axis", "Entlang einer Achse verschieben", "Mover a lo largo de un eje", "अक्ष के साथ खिसकाएँ", "Pindahkan sepanjang sumbu", "Sposta lungo un asse", "軸に沿って移動", "축을 따라 이동", "Mover ao longo de um eixo", "Переместить вдоль оси", "Eksen boyunca taşı", "Di chuyển theo trục", "沿轴移动", "النقل على محور"],
            L::ToggleShown => ["Montrer ou cacher", "Show or hide", "Ein- oder ausblenden", "Mostrar u ocultar", "दिखाएँ या छिपाएँ", "Tampilkan atau sembunyikan", "Mostra o nascondi", "表示／非表示", "표시 또는 숨기기", "Mostrar ou ocultar", "Показать или скрыть", "Göster veya gizle", "Hiện hoặc ẩn", "显示或隐藏", "إظهار أو إخفاء"],
            L::Fullscreen => ["Plein écran", "Full screen", "Vollbild", "Pantalla completa", "पूर्ण स्क्रीन", "Layar penuh", "Schermo intero", "フルスクリーン", "전체 화면", "Tela cheia", "Полный экран", "Tam ekran", "Toàn màn hình", "全屏", "ملء الشاشة"],
            L::ChooseEntity => ["Choisir un acteur", "Choose an actor", "Akteur wählen", "Elegir un actor", "एक्टर चुनें", "Pilih aktor", "Scegli un attore", "アクターを選ぶ", "액터 선택", "Escolher um ator", "Выбрать актор", "Aktör seç", "Chọn tác nhân", "选择角色", "اختيار ممثل"],
            L::ChooseFolder => ["Choisir un dossier", "Choose a folder", "Ordner wählen", "Elegir una carpeta", "फ़ोल्डर चुनें", "Pilih folder", "Scegli una cartella", "フォルダーを選ぶ", "폴더 선택", "Escolher uma pasta", "Выбрать папку", "Klasör seç", "Chọn thư mục", "选择文件夹", "اختيار مجلد"],
            L::SortFolders => ["Changer l'ordre", "Change the order", "Reihenfolge ändern", "Cambiar el orden", "क्रम बदलें", "Ubah urutan", "Cambia l'ordine", "並び順を変える", "순서 바꾸기", "Mudar a ordem", "Изменить порядок", "Sırayı değiştir", "Đổi thứ tự", "更改顺序", "تغيير الترتيب"],
            L::PerSecond => ["FPS"; 15],
            L::Milliseconds => ["ms", "ms", "ms", "ms", "मि.से.", "md", "ms", "ミリ秒", "ms", "ms", "мс", "ms", "ms", "毫秒", "مللي ث"],
            L::AtRest => ["au repos", "at rest", "in Ruhe", "en reposo", "विश्राम में", "diam", "a riposo", "待機中", "대기 중", "em repouso", "в покое", "beklemede", "đang nghỉ", "空闲", "في السكون"],
            L::PanelPlace => ["Placer des acteurs", "Place actors", "Akteure platzieren", "Colocar actores", "एक्टर रखें", "Tempatkan aktor", "Posiziona attori", "アクターを配置", "액터 배치", "Posicionar atores", "Размещение акторов", "Aktör yerleştir", "Đặt tác nhân", "放置角色", "وضع الممثلين"],
            L::PanelOutline => ["Organiseur", "Organiser", "Organisator", "Organizador", "संयोजक", "Pengatur", "Organizzatore", "オーガナイザー", "정리 도구", "Organizador", "Органайзер", "Düzenleyici", "Bộ sắp xếp", "整理器", "المنظِّم"],
            L::PanelDetails => ["Détails", "Details", "Details", "Detalles", "विवरण", "Detail", "Dettagli", "詳細", "세부 정보", "Detalhes", "Сведения", "Ayrıntılar", "Chi tiết", "详细信息", "التفاصيل"],
            L::PanelFiles => ["Navigateur de contenu", "Content browser", "Inhaltsbrowser", "Explorador de contenido", "सामग्री ब्राउज़र", "Penjelajah konten", "Browser dei contenuti", "コンテンツブラウザ", "콘텐츠 브라우저", "Navegador de conteúdo", "Обозреватель контента", "İçerik tarayıcısı", "Trình duyệt nội dung", "内容浏览器", "متصفح المحتوى"],
            L::PanelLog => ["Journal de sortie", "Output log", "Ausgabeprotokoll", "Registro de salida", "आउटपुट लॉग", "Log keluaran", "Registro di output", "出力ログ", "출력 로그", "Registro de saída", "Журнал вывода", "Çıktı günlüğü", "Nhật ký đầu ra", "输出日志", "سجل المخرجات"],
            L::Search => ["Rechercher...", "Search...", "Suchen...", "Buscar...", "खोजें...", "Cari...", "Cerca...", "検索...", "검색...", "Pesquisar...", "Поиск...", "Ara...", "Tìm kiếm...", "搜索...", "بحث..."],
            L::Category => ["Catégorie", "Category", "Kategorie", "Categoría", "श्रेणी", "Kategori", "Categoria", "カテゴリ", "범주", "Categoria", "Категория", "Kategori", "Danh mục", "类别", "الفئة"],
            L::NotYet => ["pas encore dans le moteur", "not in the engine yet", "noch nicht in der Engine", "aún no está en el motor", "अभी इंजन में नहीं", "belum ada di mesin", "non ancora nel motore", "エンジンにはまだありません", "아직 엔진에 없음", "ainda não está no motor", "пока нет в движке", "henüz motorda yok", "chưa có trong engine", "引擎中尚无", "ليس في المحرك بعد"],
            L::GroupBasic => ["Basique", "Basic", "Grundlegend", "Básico", "मूल", "Dasar", "Base", "基本", "기본", "Básico", "Основное", "Temel", "Cơ bản", "基础", "أساسي"],
            L::GroupLights => ["Lumières", "Lights", "Lichter", "Luces", "प्रकाश", "Cahaya", "Luci", "ライト", "조명", "Luzes", "Свет", "Işıklar", "Ánh sáng", "灯光", "الأضواء"],
            L::PlaceGroup => ["Groupe", "Group", "Gruppe", "Grupo", "समूह", "Grup", "Gruppo", "グループ", "그룹", "Grupo", "Группа", "Grup", "Nhóm", "组", "مجموعة"],
            L::PlaceGroupHelp => ["Un acteur vide pour ranger et déplacer d'autres acteurs ensemble", "An empty actor to sort and move other actors together", "Ein leerer Akteur, um andere zusammen zu ordnen und zu bewegen", "Un actor vacío para ordenar y mover otros juntos", "दूसरे एक्टरों को साथ रखने और खिसकाने के लिए खाली एक्टर", "Aktor kosong untuk merapikan dan memindahkan aktor lain bersama", "Un attore vuoto per ordinare e spostare altri attori insieme", "ほかのアクターをまとめて整理し動かす空のアクター", "다른 액터를 함께 정리하고 옮기는 빈 액터", "Um ator vazio para arrumar e mover outros juntos", "Пустой актор, чтобы упорядочить и двигать другие вместе", "Diğer aktörleri birlikte düzenleyip taşımak için boş aktör", "Tác nhân rỗng để xếp và di chuyển các tác nhân khác cùng nhau", "用于整理并一起移动其他角色的空角色", "ممثل فارغ لترتيب ممثلين آخرين ونقلهم معًا"],
            L::PlaceStart => ["Départ du joueur", "Player start", "Spielerstart", "Inicio del jugador", "खिलाड़ी की शुरुआत", "Awal pemain", "Partenza del giocatore", "プレイヤーの開始点", "플레이어 시작", "Início do jogador", "Старт игрока", "Oyuncu başlangıcı", "Điểm xuất phát", "玩家起点", "بداية اللاعب"],
            L::PlaceStartHelp => ["Où le joueur apparaît quand le jeu démarre", "Where the player appears when the game starts", "Wo der Spieler beim Start erscheint", "Donde aparece el jugador al empezar", "खेल शुरू होने पर खिलाड़ी कहाँ आता है", "Tempat pemain muncul saat gim dimulai", "Dove appare il giocatore all'avvio", "ゲーム開始時にプレイヤーが現れる場所", "게임이 시작될 때 플레이어가 나타나는 곳", "Onde o jogador aparece quando o jogo começa", "Где появляется игрок при старте", "Oyun başlayınca oyuncunun çıktığı yer", "Nơi người chơi xuất hiện khi trò chơi bắt đầu", "游戏开始时玩家出现的位置", "مكان ظهور اللاعب عند بدء اللعبة"],
            L::PlaceCamera => ["Caméra", "Camera", "Kamera", "Cámara", "कैमरा", "Kamera", "Camera", "カメラ", "카메라", "Câmera", "Камера", "Kamera", "Máy quay", "相机", "كاميرا"],
            L::PlaceCameraHelp => ["Un point de vue ; la caméra principale démarre le jeu", "A point of view; the main camera starts the game", "Ein Blickpunkt; die Hauptkamera startet das Spiel", "Un punto de vista; la cámara principal inicia el juego", "एक दृष्टि-बिंदु; मुख्य कैमरा खेल शुरू करता है", "Sudut pandang; kamera utama memulai gim", "Un punto di vista; la camera principale avvia il gioco", "視点。メインカメラでゲームが始まる", "시점. 주 카메라로 게임이 시작됨", "Um ponto de vista; a câmera principal inicia o jogo", "Точка зрения; главная камера начинает игру", "Bir bakış noktası; ana kamera oyunu başlatır", "Một điểm nhìn; máy quay chính mở đầu trò chơi", "一个视点；主相机开始游戏", "نقطة نظر؛ الكاميرا الرئيسية تبدأ اللعبة"],
            L::PlaceArm => ["Bras de caméra", "Camera arm", "Kameraarm", "Brazo de cámara", "कैमरा भुजा", "Lengan kamera", "Braccio della camera", "カメラアーム", "카메라 암", "Braço de câmera", "Штанга камеры", "Kamera kolu", "Cần máy quay", "相机臂", "ذراع الكاميرا"],
            L::PlaceArmHelp => ["La perche où pend la caméra de l'avatar : elle la rapproche quand un mur gêne", "The pole the avatar's camera hangs from: it comes closer when a wall is in the way", "Die Stange der Avatarkamera: sie rückt näher, wenn eine Wand stört", "La pértiga de la cámara del avatar: se acerca si una pared estorba", "अवतार के कैमरे की छड़: दीवार आने पर पास आती है", "Tiang kamera avatar: mendekat bila terhalang dinding", "L'asta della camera dell'avatar: si accorcia se un muro intralcia", "アバターのカメラを吊る棒。壁があると近づく", "아바타 카메라를 매다는 막대: 벽에 막히면 가까워짐", "A haste da câmera do avatar: aproxima-se quando uma parede atrapalha", "Штанга камеры аватара: приближается, когда мешает стена", "Avatar kamerasının asıldığı çubuk: duvar engel olunca yaklaşır", "Cần treo máy quay của nhân vật: kéo gần khi bị tường chắn", "悬挂角色相机的杆：遇墙时拉近", "العصا التي تتدلى منها كاميرا الشخصية: تقترب عند وجود جدار"],
            L::PlaceCapsule => ["Capsule", "Capsule", "Kapsel", "Cápsula", "कैप्सूल", "Kapsul", "Capsula", "カプセル", "캡슐", "Cápsula", "Капсула", "Kapsül", "Viên nang", "胶囊体", "كبسولة"],
            L::PlaceCapsuleHelp => ["Le corps de l'avatar tel que la physique le tient : il marche, saute et bute", "The avatar's body as the physics holds it: it walks, jumps and bumps", "Der Körper des Avatars für die Physik: er geht, springt und stößt an", "El cuerpo del avatar para la física: camina, salta y choca", "भौतिकी के लिए अवतार का शरीर: चलता, कूदता, टकराता है", "Tubuh avatar bagi fisika: berjalan, melompat, dan membentur", "Il corpo dell'avatar per la fisica: cammina, salta e urta", "物理が扱うアバターの体：歩き、跳び、ぶつかる", "물리가 다루는 아바타의 몸: 걷고 뛰고 부딪힘", "O corpo do avatar para a física: anda, pula e esbarra", "Тело аватара для физики: ходит, прыгает, упирается", "Fiziğin tuttuğu avatar gövdesi: yürür, zıplar, çarpar", "Thân nhân vật theo vật lý: đi, nhảy và va chạm", "物理所持的角色身体：行走、跳跃、碰撞", "جسم الشخصية كما تمسكه الفيزياء: يمشي ويقفز ويصطدم"],
            L::PlaceTrigger => ["Déclencheur", "Trigger", "Auslöser", "Disparador", "ट्रिगर", "Pemicu", "Innesco", "トリガー", "트리거", "Gatilho", "Триггер", "Tetikleyici", "Bộ kích hoạt", "触发器", "مُشغِّل"],
            L::PlaceTriggerHelp => ["Une boîte invisible qui prévient les scripts quand on y entre", "An invisible box that tells the scripts when something enters", "Eine unsichtbare Box, die Skripte beim Betreten benachrichtigt", "Una caja invisible que avisa a los scripts al entrar", "अदृश्य डिब्बा जो प्रवेश पर स्क्रिप्ट को बताता है", "Kotak tak terlihat yang memberi tahu skrip saat dimasuki", "Una scatola invisibile che avvisa gli script all'ingresso", "入るとスクリプトに知らせる見えない箱", "들어가면 스크립트에 알리는 보이지 않는 상자", "Uma caixa invisível que avisa os scripts ao entrar", "Невидимый ящик, сообщающий скриптам о входе", "Girilince betiklere haber veren görünmez kutu", "Hộp vô hình báo cho tập lệnh khi có vật đi vào", "进入时通知脚本的隐形盒子", "صندوق غير مرئي ينبه البرامج النصية عند الدخول"],
            L::PlaceCube => ["Cube", "Cube", "Würfel", "Cubo", "घन", "Kubus", "Cubo", "立方体", "큐브", "Cubo", "Куб", "Küp", "Khối lập phương", "立方体", "مكعب"],
            L::PlaceCubeHelp => ["Six faces égales — la brique avec laquelle on bâtit", "Six equal faces — the brick everything is built with", "Sechs gleiche Seiten — der Baustein für alles", "Seis caras iguales — el ladrillo con el que se construye", "छह समान फलक — निर्माण की ईंट", "Enam sisi sama — bata untuk membangun", "Sei facce uguali — il mattone con cui si costruisce", "6つの等しい面 — 組み立ての基本", "여섯 개의 같은 면 — 짓는 데 쓰는 벽돌", "Seis faces iguais — o tijolo com que se constrói", "Шесть равных граней — кирпич для постройки", "Altı eşit yüz — inşa edilen tuğla", "Sáu mặt bằng nhau — viên gạch để dựng", "六个相等的面——搭建的砖块", "ستة أوجه متساوية — اللبنة التي يُبنى بها"],
            L::PlaceSphere => ["Sphère", "Sphere", "Kugel", "Esfera", "गोला", "Bola", "Sfera", "球", "구", "Esfera", "Сфера", "Küre", "Hình cầu", "球体", "كرة"],
            L::PlaceSphereHelp => ["Une boule lisse, 48 segments sur 24", "A smooth ball, 48 segments by 24", "Eine glatte Kugel, 48 mal 24 Segmente", "Una bola lisa, 48 por 24 segmentos", "चिकनी गेंद, 48 गुणा 24 खंड", "Bola halus, 48 kali 24 segmen", "Una palla liscia, 48 per 24 segmenti", "滑らかな球、48×24 分割", "매끈한 공, 48×24 분할", "Uma bola lisa, 48 por 24 segmentos", "Гладкий шар, 48 на 24 сегмента", "Pürüzsüz top, 48'e 24 dilim", "Quả cầu trơn, 48 × 24 đoạn", "光滑的球，48×24 段", "كرة ملساء، 48 في 24 قطعة"],
            L::PlacePoint => ["Ponctuelle", "Point", "Punktlicht", "Puntual", "बिंदु", "Titik", "Puntiforme", "ポイント", "포인트", "Pontual", "Точечный", "Noktasal", "Điểm", "点光源", "نقطي"],
            L::PlacePointHelp => ["Rayonne dans toutes les directions depuis un point", "Shines in every direction from a point", "Strahlt von einem Punkt in alle Richtungen", "Ilumina en todas direcciones desde un punto", "एक बिंदु से सभी दिशाओं में चमकता है", "Bersinar ke segala arah dari satu titik", "Irradia in tutte le direzioni da un punto", "一点から全方向に照らす", "한 점에서 모든 방향으로 비춤", "Ilumina em todas as direções a partir de um ponto", "Светит во все стороны из точки", "Bir noktadan her yöne ışır", "Tỏa sáng mọi hướng từ một điểm", "从一点向四面照射", "يضيء في كل الاتجاهات من نقطة"],
            L::PlaceSun => ["Directionnelle (soleil)", "Directional (sun)", "Gerichtet (Sonne)", "Direccional (sol)", "दिशात्मक (सूर्य)", "Terarah (matahari)", "Direzionale (sole)", "ディレクショナル（太陽）", "방향성 (태양)", "Direcional (sol)", "Направленный (солнце)", "Yönlü (güneş)", "Định hướng (mặt trời)", "平行光（太阳）", "اتجاهي (شمس)"],
            L::PlaceSunHelp => ["Une lumière parallèle venue de l'infini, comme le soleil", "A parallel light from infinity, like the sun", "Paralleles Licht aus dem Unendlichen, wie die Sonne", "Una luz paralela venida del infinito, como el sol", "अनंत से आती समानांतर रोशनी, सूर्य की तरह", "Cahaya sejajar dari tak hingga, seperti matahari", "Una luce parallela dall'infinito, come il sole", "無限遠からの平行光、太陽のように", "무한히 먼 곳에서 오는 평행광, 태양처럼", "Uma luz paralela vinda do infinito, como o sol", "Параллельный свет из бесконечности, как солнце", "Sonsuzdan gelen paralel ışık, güneş gibi", "Ánh sáng song song từ vô cực, như mặt trời", "来自无穷远的平行光，如太阳", "ضوء متوازٍ من اللانهاية، كالشمس"],
            L::PlaceSpot => ["Projecteur", "Spot", "Scheinwerfer", "Foco", "स्पॉट", "Sorot", "Faretto", "スポット", "스포트", "Holofote", "Прожектор", "Spot", "Đèn rọi", "聚光灯", "كشاف"],
            L::PlaceSpotHelp => ["Un cône de lumière, avec son angle et son bord adouci", "A cone of light, with its angle and its soft edge", "Ein Lichtkegel mit Winkel und weichem Rand", "Un cono de luz, con su ángulo y su borde suave", "प्रकाश का शंकु, अपने कोण और कोमल किनारे के साथ", "Kerucut cahaya, dengan sudut dan tepi lembut", "Un cono di luce, con angolo e bordo sfumato", "角度とやわらかな縁を持つ光の円錐", "각도와 부드러운 가장자리를 가진 빛의 원뿔", "Um cone de luz, com seu ângulo e borda suave", "Конус света с углом и мягким краем", "Açısı ve yumuşak kenarıyla bir ışık konisi", "Nón sáng, có góc và viền mềm", "带角度和柔和边缘的光锥", "مخروط ضوء بزاويته وحافته الناعمة"],
            L::SceneOrder => ["Ordre de la scène", "Scene order", "Szenenreihenfolge", "Orden de la escena", "दृश्य क्रम", "Urutan adegan", "Ordine della scena", "シーン順", "장면 순서", "Ordem da cena", "Порядок сцены", "Sahne sırası", "Thứ tự cảnh", "场景顺序", "ترتيب المشهد"],
            L::SceneRoot => ["Scène", "Scene", "Szene", "Escena", "दृश्य", "Adegan", "Scena", "シーン", "장면", "Cena", "Сцена", "Sahne", "Cảnh", "场景", "المشهد"],
            L::SectionScene => ["Scène", "Scene", "Szene", "Escena", "दृश्य", "Adegan", "Scena", "シーン", "장면", "Cena", "Сцена", "Sahne", "Cảnh", "场景", "المشهد"],
            L::SectionBackground => ["Arrière-plan", "Background", "Hintergrund", "Fondo", "पृष्ठभूमि", "Latar", "Sfondo", "背景", "배경", "Fundo", "Фон", "Arka plan", "Nền", "背景", "الخلفية"],
            L::SectionAtmosphere => ["Atmosphère", "Atmosphere", "Atmosphäre", "Atmósfera", "वायुमंडल", "Atmosfer", "Atmosfera", "大気", "대기", "Atmosfera", "Атмосфера", "Atmosfer", "Khí quyển", "大气", "الغلاف الجوي"],
            L::SectionSun => ["Soleil", "Sun", "Sonne", "Sol", "सूर्य", "Matahari", "Sole", "太陽", "태양", "Sol", "Солнце", "Güneş", "Mặt trời", "太阳", "الشمس"],
            L::SectionSkyLight => ["Lumière du ciel", "Sky light", "Himmelslicht", "Luz del cielo", "आकाश प्रकाश", "Cahaya langit", "Luce del cielo", "天空光", "하늘빛", "Luz do céu", "Свет неба", "Gök ışığı", "Ánh sáng bầu trời", "天空光", "ضوء السماء"],
            L::SectionFog => ["Brouillard de hauteur", "Height fog", "Höhennebel", "Niebla de altura", "ऊँचाई कोहरा", "Kabut ketinggian", "Nebbia d'altezza", "高さフォグ", "높이 안개", "Névoa de altura", "Высотный туман", "Yükseklik sisi", "Sương mù theo độ cao", "高度雾", "ضباب الارتفاع"],
            L::SectionClouds => ["Nuages", "Clouds", "Wolken", "Nubes", "बादल", "Awan", "Nuvole", "雲", "구름", "Nuvens", "Облака", "Bulutlar", "Mây", "云", "السحب"],
            L::SectionActor => ["Acteur", "Actor", "Akteur", "Actor", "एक्टर", "Aktor", "Attore", "アクター", "액터", "Ator", "Актор", "Aktör", "Tác nhân", "角色", "الممثل"],
            L::SectionTransform => ["Transformation", "Transform", "Transformation", "Transformación", "रूपांतरण", "Transformasi", "Trasformazione", "トランスフォーム", "변환", "Transformação", "Преобразование", "Dönüşüm", "Biến đổi", "变换", "التحويل"],
            L::SectionLook => ["Apparence", "Look", "Aussehen", "Apariencia", "रूप", "Tampilan", "Aspetto", "外観", "모양", "Aparência", "Внешний вид", "Görünüm", "Diện mạo", "外观", "المظهر"],
            L::SectionMotion => ["Mouvement", "Motion", "Bewegung", "Movimiento", "गति", "Gerak", "Movimento", "動き", "움직임", "Movimento", "Движение", "Hareket", "Chuyển động", "运动", "الحركة"],
            L::FieldName => ["Nom", "Name", "Name", "Nombre", "नाम", "Nama", "Nome", "名前", "이름", "Nome", "Имя", "Ad", "Tên", "名称", "الاسم"],
            L::FieldFile => ["Fichier", "File", "Datei", "Archivo", "फ़ाइल", "Berkas", "File", "ファイル", "파일", "Arquivo", "Файл", "Dosya", "Tệp", "文件", "الملف"],
            L::FieldActors => ["Acteurs", "Actors", "Akteure", "Actores", "एक्टर", "Aktor", "Attori", "アクター", "액터", "Atores", "Акторы", "Aktörler", "Tác nhân", "角色", "الممثلون"],
            L::FieldLights => ["Lumières", "Lights", "Lichter", "Luces", "प्रकाश", "Cahaya", "Luci", "ライト", "조명", "Luzes", "Свет", "Işıklar", "Ánh sáng", "灯光", "الأضواء"],
            L::FieldBackground => ["Fond", "Background", "Hintergrund", "Fondo", "पृष्ठभूमि", "Latar", "Sfondo", "背景", "배경", "Fundo", "Фон", "Arka plan", "Nền", "背景", "الخلفية"],
            L::FieldSky => ["Ciel", "Sky", "Himmel", "Cielo", "आकाश", "Langit", "Cielo", "空", "하늘", "Céu", "Небо", "Gök", "Bầu trời", "天空", "السماء"],
            L::FieldBackgroundColour => ["Couleur du fond", "Background colour", "Hintergrundfarbe", "Color de fondo", "पृष्ठभूमि रंग", "Warna latar", "Colore di sfondo", "背景色", "배경색", "Cor de fundo", "Цвет фона", "Arka plan rengi", "Màu nền", "背景颜色", "لون الخلفية"],
            L::FieldShown => ["Visible", "Visible", "Sichtbar", "Visible", "दृश्य", "Terlihat", "Visibile", "表示", "표시", "Visível", "Видимый", "Görünür", "Hiển thị", "可见", "مرئي"],
            L::FieldPosition => ["Position (m)", "Position (m)", "Position (m)", "Posición (m)", "स्थिति (मी)", "Posisi (m)", "Posizione (m)", "位置 (m)", "위치 (m)", "Posição (m)", "Позиция (м)", "Konum (m)", "Vị trí (m)", "位置 (米)", "الموضع (م)"],
            L::FieldRotation => ["Rotation (°)", "Rotation (°)", "Drehung (°)", "Rotación (°)", "घूर्णन (°)", "Rotasi (°)", "Rotazione (°)", "回転 (°)", "회전 (°)", "Rotação (°)", "Поворот (°)", "Dönüş (°)", "Xoay (°)", "旋转 (°)", "الدوران (°)"],
            L::FieldScale => ["Échelle", "Scale", "Skalierung", "Escala", "पैमाना", "Skala", "Scala", "スケール", "크기", "Escala", "Масштаб", "Ölçek", "Tỉ lệ", "缩放", "المقياس"],
            L::FieldColour => ["Couleur", "Colour", "Farbe", "Color", "रंग", "Warna", "Colore", "色", "색", "Cor", "Цвет", "Renk", "Màu", "颜色", "اللون"],
            L::FieldVelocity => ["Vitesse (m/pas)", "Velocity (m/step)", "Geschwindigkeit (m/Schritt)", "Velocidad (m/paso)", "वेग (मी/चरण)", "Kecepatan (m/langkah)", "Velocità (m/passo)", "速度 (m/ステップ)", "속도 (m/단계)", "Velocidade (m/passo)", "Скорость (м/шаг)", "Hız (m/adım)", "Vận tốc (m/bước)", "速度 (米/步)", "السرعة (م/خطوة)"],
            L::FieldKind => ["Sorte", "Kind", "Art", "Tipo", "प्रकार", "Jenis", "Tipo", "種類", "종류", "Tipo", "Вид", "Tür", "Loại", "种类", "النوع"],
            L::PhysicalSky => ["Ciel physique", "Physical sky", "Physikalischer Himmel", "Cielo físico", "भौतिक आकाश", "Langit fisik", "Cielo fisico", "物理ベースの空", "물리 하늘", "Céu físico", "Физическое небо", "Fiziksel gök", "Bầu trời vật lý", "物理天空", "سماء فيزيائية"],
            L::NoneChosen => ["Aucun", "None", "Keiner", "Ninguno", "कोई नहीं", "Tidak ada", "Nessuno", "なし", "없음", "Nenhum", "Нет", "Yok", "Không", "无", "لا شيء"],
            L::KindPlane => ["Sol", "Floor", "Boden", "Suelo", "फ़र्श", "Lantai", "Pavimento", "床", "바닥", "Chão", "Пол", "Zemin", "Sàn", "地面", "أرضية"],
            L::KindCube => ["Boîte", "Box", "Box", "Caja", "डिब्बा", "Kotak", "Scatola", "ボックス", "상자", "Caixa", "Коробка", "Kutu", "Hộp", "盒子", "صندوق"],
            L::KindSun => ["Lumière directionnelle", "Directional light", "Gerichtetes Licht", "Luz direccional", "दिशात्मक प्रकाश", "Cahaya terarah", "Luce direzionale", "ディレクショナルライト", "방향성 조명", "Luz direcional", "Направленный свет", "Yönlü ışık", "Ánh sáng định hướng", "平行光", "ضوء اتجاهي"],
            L::KindAmbient => ["Lumière ambiante", "Ambient light", "Umgebungslicht", "Luz ambiental", "परिवेशी प्रकाश", "Cahaya sekitar", "Luce ambientale", "環境光", "주변광", "Luz ambiente", "Рассеянный свет", "Ortam ışığı", "Ánh sáng môi trường", "环境光", "ضوء محيط"],
            L::KindCamera => ["Caméra", "Camera", "Kamera", "Cámara", "कैमरा", "Kamera", "Camera", "カメラ", "카메라", "Câmera", "Камера", "Kamera", "Máy quay", "相机", "كاميرا"],
            L::ModeSelect => ["Mode sélection", "Select mode", "Auswahlmodus", "Modo selección", "चयन मोड", "Mode pilih", "Modalità selezione", "選択モード", "선택 모드", "Modo seleção", "Режим выбора", "Seçim modu", "Chế độ chọn", "选择模式", "وضع التحديد"],
            L::Oriented => ["Orienté", "Oriented", "Ausgerichtet", "Orientado", "उन्मुख", "Terorientasi", "Orientato", "ローカル", "로컬", "Orientado", "Локально", "Yönelimli", "Theo hướng", "局部", "موجَّه"],
            L::Yaw => ["Lacet", "Yaw", "Gieren", "Guiñada", "यॉ", "Yaw", "Imbardata", "ヨー", "요", "Guinada", "Рыскание", "Sapma", "Góc lệch", "偏航", "الانعراج"],
            L::Pitch => ["Tangage", "Pitch", "Neigung", "Cabeceo", "पिच", "Pitch", "Beccheggio", "ピッチ", "피치", "Arfagem", "Тангаж", "Yunuslama", "Góc nghiêng", "俯仰", "الميل"],
            L::Metres => ["m", "m", "m", "m", "मी", "m", "m", "m", "m", "m", "м", "m", "m", "米", "م"],
            L::MyLibrary => ["Ma bibliothèque", "My library", "Meine Bibliothek", "Mi biblioteca", "मेरी लाइब्रेरी", "Pustaka saya", "La mia libreria", "マイライブラリ", "내 라이브러리", "Minha biblioteca", "Моя библиотека", "Kitaplığım", "Thư viện của tôi", "我的库", "مكتبتي"],
            L::Collections => ["Collections", "Collections", "Sammlungen", "Colecciones", "संग्रह", "Koleksi", "Raccolte", "コレクション", "컬렉션", "Coleções", "Коллекции", "Koleksiyonlar", "Bộ sưu tập", "收藏集", "المجموعات"],
            L::Favourites => ["Favoris", "Favourites", "Favoriten", "Favoritos", "पसंदीदा", "Favorit", "Preferiti", "お気に入り", "즐겨찾기", "Favoritos", "Избранное", "Sık kullanılanlar", "Yêu thích", "收藏夹", "المفضلة"],
            L::SortAscending => ["Nom, de A à Z", "Name, A to Z", "Name, A bis Z", "Nombre, de A a Z", "नाम, A से Z", "Nama, A ke Z", "Nome, dalla A alla Z", "名前 A→Z", "이름, A→Z", "Nome, de A a Z", "Имя, от А до Я", "Ad, A'dan Z'ye", "Tên, A đến Z", "名称 A→Z", "الاسم، من أ إلى ي"],
            L::SortDescending => ["Nom, de Z à A", "Name, Z to A", "Name, Z bis A", "Nombre, de Z a A", "नाम, Z से A", "Nama, Z ke A", "Nome, dalla Z alla A", "名前 Z→A", "이름, Z→A", "Nome, de Z a A", "Имя, от Я до А", "Ad, Z'den A'ya", "Tên, Z đến A", "名称 Z→A", "الاسم، من ي إلى أ"],
            L::ColumnName => ["Nom", "Name", "Name", "Nombre", "नाम", "Nama", "Nome", "名前", "이름", "Nome", "Имя", "Ad", "Tên", "名称", "الاسم"],
            L::ColumnType => ["Type", "Type", "Typ", "Tipo", "प्रकार", "Tipe", "Tipo", "種類", "유형", "Tipo", "Тип", "Tür", "Loại", "类型", "النوع"],
            L::ColumnSize => ["Taille", "Size", "Größe", "Tamaño", "आकार", "Ukuran", "Dimensione", "サイズ", "크기", "Tamanho", "Размер", "Boyut", "Kích thước", "大小", "الحجم"],
            L::ColumnModified => ["Modifié", "Modified", "Geändert", "Modificado", "संशोधित", "Diubah", "Modificato", "更新日", "수정됨", "Modificado", "Изменён", "Değiştirildi", "Đã sửa", "修改时间", "تاريخ التعديل"],
            L::Folder => ["Dossier", "Folder", "Ordner", "Carpeta", "फ़ोल्डर", "Folder", "Cartella", "フォルダー", "폴더", "Pasta", "Папка", "Klasör", "Thư mục", "文件夹", "مجلد"],
            L::Items => ["{} éléments", "{} items", "{} Elemente", "{} elementos", "{} आइटम", "{} item", "{} elementi", "{} 項目", "항목 {}개", "{} itens", "Элементов: {}", "{} öğe", "{} mục", "{} 项", "{} عنصر"],
            L::ItemOne => ["{} élément", "{} item", "{} Element", "{} elemento", "{} आइटम", "{} item", "{} elemento", "{} 項目", "항목 {}개", "{} item", "Элементов: {}", "{} öğe", "{} mục", "{} 项", "{} عنصر"],
            L::Browser => ["Navigateur", "Browser", "Browser", "Explorador", "ब्राउज़र", "Penjelajah", "Browser", "ブラウザ", "브라우저", "Navegador", "Обозреватель", "Tarayıcı", "Trình duyệt", "浏览器", "المتصفح"],
            L::ActorsSelected => ["{} acteurs · {} sélectionnés", "{} actors · {} selected", "{} Akteure · {} ausgewählt", "{} actores · {} seleccionados", "{} एक्टर · {} चयनित", "{} aktor · {} dipilih", "{} attori · {} selezionati", "アクター {} · 選択 {}", "액터 {} · 선택 {}", "{} atores · {} selecionados", "Акторов: {} · выбрано: {}", "{} aktör · {} seçili", "{} tác nhân · {} đã chọn", "{} 个角色 · 已选 {}", "{} ممثلين · {} محدد"],
            L::BridgeOff => ["IA : pont coupé", "AI: bridge off", "KI: Brücke getrennt", "IA: puente cortado", "एआई: पुल बंद", "AI: jembatan putus", "IA: ponte interrotto", "AI：ブリッジ切断", "AI: 브리지 끊김", "IA: ponte cortada", "ИИ: мост отключён", "YZ: köprü kapalı", "AI: cầu nối ngắt", "AI：桥接已断开", "الذكاء الاصطناعي: الجسر مقطوع"],
            L::ByKey => ["touche", "key", "Taste", "tecla", "कुंजी", "tombol", "tasto", "キー", "키", "tecla", "клавиша", "tuş", "phím", "按键", "مفتاح"],
            L::ByButton => ["bouton", "button", "Schaltfläche", "botón", "बटन", "tombol", "pulsante", "ボタン", "버튼", "botão", "кнопка", "düğme", "nút", "按钮", "زر"],
            L::ByMenu => ["menu", "menu", "Menü", "menú", "मेनू", "menu", "menu", "メニュー", "메뉴", "menu", "меню", "menü", "trình đơn", "菜单", "قائمة"],
            L::ByMouse => ["souris", "mouse", "Maus", "ratón", "माउस", "tetikus", "mouse", "マウス", "마우스", "mouse", "мышь", "fare", "chuột", "鼠标", "فأرة"],
            L::Done => ["fait", "done", "erledigt", "hecho", "पूर्ण", "selesai", "fatto", "完了", "완료", "feito", "готово", "tamam", "xong", "完成", "تم"],
            L::RefusedMost => ["refusé : la nuée est à sa limite", "refused: the swarm is at its limit", "abgelehnt: der Schwarm ist an seiner Grenze", "rechazado: el enjambre está en su límite", "अस्वीकृत: झुंड अपनी सीमा पर है", "ditolak: kawanan ada di batasnya", "rifiutato: lo sciame è al suo limite", "拒否：群れは上限です", "거부: 무리가 한계에 있음", "recusado: o enxame está no limite", "отказ: рой на пределе", "reddedildi: sürü sınırında", "từ chối: bầy đã ở giới hạn", "拒绝：群已达上限", "مرفوض: السرب عند حده"],
            L::RefusedMaking => ["refusé : un monde se construit", "refused: a world is being made", "abgelehnt: eine Welt entsteht", "rechazado: se está creando un mundo", "अस्वीकृत: एक दुनिया बन रही है", "ditolak: dunia sedang dibuat", "rifiutato: si sta creando un mondo", "拒否：ワールドを作成中", "거부: 월드를 만드는 중", "recusado: um mundo está sendo criado", "отказ: создаётся мир", "reddedildi: bir dünya kuruluyor", "từ chối: đang dựng một thế giới", "拒绝：正在创建世界", "مرفوض: يجري إنشاء عالم"],
            L::RefusedNoneChosen => ["refusé : aucun acteur choisi", "refused: no actor chosen", "abgelehnt: kein Akteur gewählt", "rechazado: ningún actor elegido", "अस्वीकृत: कोई एक्टर चुना नहीं", "ditolak: tidak ada aktor dipilih", "rifiutato: nessun attore scelto", "拒否：アクター未選択", "거부: 선택된 액터 없음", "recusado: nenhum ator escolhido", "отказ: актор не выбран", "reddedildi: seçili aktör yok", "từ chối: chưa chọn tác nhân", "拒绝：未选择角色", "مرفوض: لم يُختر ممثل"],
            L::RefusedNothingToUndo => ["refusé : rien à annuler", "refused: nothing to undo", "abgelehnt: nichts rückgängig zu machen", "rechazado: nada que deshacer", "अस्वीकृत: पूर्ववत करने को कुछ नहीं", "ditolak: tidak ada yang diurungkan", "rifiutato: niente da annullare", "拒否：取り消す操作なし", "거부: 취소할 것 없음", "recusado: nada para desfazer", "отказ: нечего отменять", "reddedildi: geri alınacak şey yok", "từ chối: không có gì để hoàn tác", "拒绝：没有可撤销的操作", "مرفوض: لا شيء للتراجع"],
            L::RefusedNothingToRedo => ["refusé : rien à rétablir", "refused: nothing to redo", "abgelehnt: nichts zu wiederholen", "rechazado: nada que rehacer", "अस्वीकृत: दोबारा करने को कुछ नहीं", "ditolak: tidak ada yang diulang", "rifiutato: niente da ripristinare", "拒否：やり直す操作なし", "거부: 다시 실행할 것 없음", "recusado: nada para refazer", "отказ: нечего повторять", "reddedildi: yinelenecek şey yok", "từ chối: không có gì để làm lại", "拒绝：没有可重做的操作", "مرفوض: لا شيء للإعادة"],
            L::RefusedGone => ["refusé : l'acteur n'existe plus", "refused: the actor is gone", "abgelehnt: der Akteur ist weg", "rechazado: el actor ya no existe", "अस्वीकृत: एक्टर अब नहीं है", "ditolak: aktor sudah tidak ada", "rifiutato: l'attore non c'è più", "拒否：アクターはもうない", "거부: 액터가 없음", "recusado: o ator não existe mais", "отказ: актора больше нет", "reddedildi: aktör artık yok", "từ chối: tác nhân không còn", "拒绝：角色已不存在", "مرفوض: الممثل لم يعد موجودًا"],
            L::RefusedNotMovable => ["refusé : cet acteur n'a pas de forme à déplacer", "refused: this actor has no shape to move", "abgelehnt: dieser Akteur hat keine Form", "rechazado: este actor no tiene forma que mover", "अस्वीकृत: इस एक्टर का कोई आकार नहीं", "ditolak: aktor ini tidak punya bentuk", "rifiutato: questo attore non ha forma", "拒否：このアクターには形がない", "거부: 이 액터는 모양이 없음", "recusado: este ator não tem forma", "отказ: у актора нет формы", "reddedildi: bu aktörün şekli yok", "từ chối: tác nhân này không có hình", "拒绝：此角色没有形状", "مرفوض: لا شكل لهذا الممثل"],
            L::LogEmpty => ["Aucune commande jouée pour l'instant.", "No command played yet.", "Noch kein Befehl ausgeführt.", "Aún no se ha ejecutado ningún comando.", "अभी तक कोई आदेश नहीं चला।", "Belum ada perintah dijalankan.", "Nessun comando eseguito finora.", "まだコマンドは実行されていません。", "아직 실행된 명령이 없습니다.", "Nenhum comando executado ainda.", "Команды ещё не выполнялись.", "Henüz komut çalıştırılmadı.", "Chưa chạy lệnh nào.", "尚未执行任何命令。", "لم يُنفَّذ أي أمر بعد."],
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_language_is_read_from_its_code_and_numbers_take_its_decimal_sign() {
        assert_eq!(Language::from_code("fr_FR.UTF-8"), Some(Language::French));
        assert_eq!(Language::from_code("en-GB"), Some(Language::English));
        assert_eq!(Language::from_code("zz"), None);
        for (language, code) in LANGUAGES {
            assert_eq!(language.code(), code);
        }
        let mut out = String::with_capacity(32);
        decimal(&mut out, 2.614, 2, Language::French);
        assert_eq!(out, "2,61");
        out.clear();
        decimal(&mut out, 2.614, 1, Language::English);
        assert_eq!(out, "2.6");
        let room = out.capacity();
        out.clear();
        fill(
            &mut out,
            Label::ActorsSelected.text(Language::French),
            &["5", "0"],
        );
        assert_eq!(out, "5 acteurs · 0 sélectionnés");
        assert_eq!(out.capacity(), room);
    }

    #[test]
    fn every_label_has_its_words_in_every_language() {
        for label in [
            Label::Brand,
            Label::PanelDetails,
            Label::LogEmpty,
            Label::Items,
        ] {
            for (language, _) in LANGUAGES {
                assert!(!label.text(language).is_empty());
            }
        }
        // A label with a number keeps its place for it in every language.
        for label in [Label::Items, Label::ActorsSelected, Label::RefusedMost] {
            let holes = label.text(Language::French).matches("{}").count();
            for (language, _) in LANGUAGES {
                assert_eq!(
                    label.text(language).matches("{}").count(),
                    holes,
                    "{label:?}"
                );
            }
        }
    }
}
