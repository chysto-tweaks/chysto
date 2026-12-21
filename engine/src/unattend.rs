//! A drive for a clean install of Windows that ends with CHYSTO's profile.
//!
//! `autounattend.xml` at the root of a Windows install drive answers the
//! setup's questions: it makes a local account, skips the Microsoft account
//! screens and, at the first sign-in, runs CHYSTO from the same drive on the
//! saved profile. It never touches disks or partitions (the person picks the
//! disk as usual) and holds no product key.

use std::fs;
use std::path::Path;

use serde::{Deserialize, Serialize};

/// The folder on the drive that holds CHYSTO and the profile.
pub const FOLDER: &str = "chysto";
pub const EXE: &str = "CHYSTO-portable.exe";
pub const PROFILE: &str = "profile.chysto";
pub const ANSWER_FILE: &str = "autounattend.xml";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Region {
    /// Ukrainian formats, Ukrainian and English keyboards.
    Ukraine,
    /// US formats and keyboard.
    UnitedStates,
}

impl Region {
    fn locale(self) -> &'static str {
        match self {
            Region::Ukraine => "uk-UA",
            Region::UnitedStates => "en-US",
        }
    }

    fn keyboards(self) -> &'static str {
        match self {
            Region::Ukraine => "0422:00000422;0409:00000409",
            Region::UnitedStates => "0409:00000409",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct Options {
    pub region: Region,
    pub user: String,
    /// May be empty. Windows needs it in plain text in the file.
    pub password: String,
    /// Install the programs of the profile too.
    pub apps: bool,
}

/// Why the drive was not written.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Refusal {
    /// The account name is empty, too long, or holds a character Windows forbids.
    BadUser,
    /// The name is one Windows keeps for itself.
    ReservedUser,
    /// The folder already has an answer file; the person has to agree to replace it.
    Exists,
}

const RESERVED: [&str; 6] = ["administrator", "guest", "defaultaccount", "wdagutilityaccount", "system", "none"];

/// Checks an account name the way Windows does: up to 20 characters, none of
/// `" / \ [ ] : ; | = , + * ? < > @`, not only dots and spaces, not a built-in name.
pub fn check_user(name: &str) -> Result<(), Refusal> {
    let forbidden = |c: char| "\"/\\[]:;|=,+*?<>@".contains(c) || c.is_control();
    if name.is_empty() || name.chars().count() > 20 || name.chars().any(forbidden) || name.chars().all(|c| c == '.' || c == ' ') {
        return Err(Refusal::BadUser);
    }
    if RESERVED.contains(&name.to_lowercase().as_str()) {
        return Err(Refusal::ReservedUser);
    }
    Ok(())
}

fn escape(text: &str) -> String {
    text.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;").replace('\'', "&apos;")
}

/// The command the first sign-in runs: it looks for the drive with the
/// profile and starts CHYSTO from it, waiting until it is done.
pub fn first_logon_command(apps: bool) -> String {
    let apps = if apps { " --apps" } else { "" };
    format!(
        "cmd /c for %d in (C D E F G H I J K L M N O P Q R S T U V W X Y Z) do \
         if exist %d:\\{FOLDER}\\{PROFILE} start \"\" /wait %d:\\{FOLDER}\\{EXE} apply %d:\\{FOLDER}\\{PROFILE}{apps} --quiet"
    )
}

/// Windows adds one to `LogonCount`, so a count of 1 would sign in on its own
/// twice. Microsoft's answer is to set the count to 0 at the first sign-in:
/// https://learn.microsoft.com/windows-hardware/customize/desktop/unattend/microsoft-windows-shell-setup-autologon-logoncount
pub const STOP_AUTOLOGON: &str = r#"reg add "HKLM\SOFTWARE\Microsoft\Windows NT\CurrentVersion\Winlogon" /v AutoLogonCount /t REG_DWORD /d 0 /f"#;

const COMPONENT: &str =  r#"processorArchitecture="amd64" publicKeyToken="31bf3856ad364e35" language="neutral" versionScope="nonSxS""#;

/// The answer file for these options.
pub fn answer_file(options: &Options) -> Result<String, Refusal> {
    check_user(&options.user)?;
    let (user, password) = (escape(&options.user), escape(&options.password));
    let (locale, keyboards) = (options.region.locale(), options.region.keyboards());
    let command = escape(&first_logon_command(options.apps));
    Ok(format!(
        r#"<?xml version="1.0" encoding="utf-8"?>
<!-- Made by CHYSTO. It answers Windows setup and runs CHYSTO at the first sign-in.
     It does not touch disks or partitions and holds no product key. -->
<unattend xmlns="urn:schemas-microsoft-com:unattend" xmlns:wcm="http://schemas.microsoft.com/WMIConfig/2002/State">
  <settings pass="windowsPE">
    <component name="Microsoft-Windows-Setup" {COMPONENT}>
      <UserData>
        <AcceptEula>true</AcceptEula>
      </UserData>
    </component>
  </settings>
  <settings pass="oobeSystem">
    <component name="Microsoft-Windows-International-Core" {COMPONENT}>
      <InputLocale>{keyboards}</InputLocale>
      <SystemLocale>{locale}</SystemLocale>
      <UserLocale>{locale}</UserLocale>
    </component>
    <component name="Microsoft-Windows-Shell-Setup" {COMPONENT}>
      <OOBE>
        <HideEULAPage>true</HideEULAPage>
        <HideOEMRegistrationScreen>true</HideOEMRegistrationScreen>
        <HideOnlineAccountScreens>true</HideOnlineAccountScreens>
        <ProtectYourPC>3</ProtectYourPC>
      </OOBE>
      <UserAccounts>
        <LocalAccounts>
          <LocalAccount wcm:action="add">
            <Name>{user}</Name>
            <DisplayName>{user}</DisplayName>
            <Group>Administrators</Group>
            <Password>
              <Value>{password}</Value>
              <PlainText>true</PlainText>
            </Password>
          </LocalAccount>
        </LocalAccounts>
      </UserAccounts>
      <AutoLogon>
        <Enabled>true</Enabled>
        <LogonCount>1</LogonCount>
        <Username>{user}</Username>
        <Password>
          <Value>{password}</Value>
          <PlainText>true</PlainText>
        </Password>
      </AutoLogon>
      <FirstLogonCommands>
        <SynchronousCommand wcm:action="add">
          <Order>1</Order>
          <CommandLine>{STOP_AUTOLOGON}</CommandLine>
          <Description>No more automatic sign-ins</Description>
          <RequiresUserInput>false</RequiresUserInput>
        </SynchronousCommand>
        <SynchronousCommand wcm:action="add">
          <Order>2</Order>
          <CommandLine>{command}</CommandLine>
          <Description>CHYSTO</Description>
          <RequiresUserInput>false</RequiresUserInput>
        </SynchronousCommand>
      </FirstLogonCommands>
    </component>
  </settings>
</unattend>
"#
    ))
}

/// Writes the answer file, CHYSTO and the profile into `root`, the root of
/// the drive with Windows setup on it.
pub fn write(root: &Path, options: &Options, profile: &str, exe: &Path, replace: bool) -> Result<Result<(), Refusal>, std::io::Error> {
    let xml = match answer_file(options) {
        Ok(xml) => xml,
        Err(refusal) => return Ok(Err(refusal)),
    };
    let answer = root.join(ANSWER_FILE);
    if answer.exists() && !replace {
        return Ok(Err(Refusal::Exists));
    }
    let folder = root.join(FOLDER);
    fs::create_dir_all(&folder)?;
    fs::copy(exe, folder.join(EXE))?;
    fs::write(folder.join(PROFILE), profile)?;
    fs::write(answer, xml)?;
    Ok(Ok(()))
}