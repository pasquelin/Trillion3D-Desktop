//! The boxes of Windows on the screen, found by the title of their bar and answered by the messages of a
//! person: the machines of GitHub give the keys of a real keyboard to another window at times.

use crate::powershell::powershell;

/// Fixed (format): the message of a key pressed, and that of a button clicked.
pub(crate) const KEY: u32 = 0x0100;
pub(crate) const CLICK: u32 = 0x0111;

/// What `question` gives, `Next` finding the window after another by its title.
pub(crate) fn user32(question: &str) -> Result<String, String> {
    powershell(&format!(
        "Add-Type -Namespace Test -Name User32 -MemberDefinition '\
         [DllImport(\"user32.dll\", CharSet = CharSet.Unicode)] public static extern \
         IntPtr FindWindowEx(IntPtr parent, IntPtr after, string kind, string title); \
         [DllImport(\"user32.dll\")] \
         public static extern bool IsWindowEnabled(IntPtr window); \
         [DllImport(\"user32.dll\", CharSet = CharSet.Unicode)] public static extern \
         IntPtr SendMessage(IntPtr window, uint message, IntPtr zero, string text); \
         [DllImport(\"user32.dll\")] public static extern \
         bool PostMessage(IntPtr window, uint message, IntPtr button, IntPtr from);'; \
         function Next($after, $title) {{ \
         [Test.User32]::FindWindowEx(0, $after, [NullString]::Value, $title) }}; {question}"
    ))
}

/// Hands a message to the box `title`.
pub(crate) fn tell(title: &str, message: u32, number: u32) -> Result<(), String> {
    let said = user32(&format!(
        "[Test.User32]::PostMessage((Next 0 '{title}'), {message}, {number}, 0)"
    ))?;
    (said == "True")
        .then_some(())
        .ok_or_else(|| format!("the box takes no message: {said}"))
}

/// Whether the box `title` is on the screen.
pub(crate) fn on_screen(title: &str) -> Result<bool, String> {
    Ok(user32(&format!("(Next 0 '{title}') -ne 0"))? == "True")
}

/// How many windows of the test take neither the mouse nor the keys.
pub(crate) fn windows_held() -> Result<String, String> {
    user32(
        "$held = 0; $window = Next 0 'header'; while ($window -ne 0) { \
         if (-not [Test.User32]::IsWindowEnabled($window)) { $held += 1 }; \
         $window = Next $window 'header' }; $held",
    )
}
