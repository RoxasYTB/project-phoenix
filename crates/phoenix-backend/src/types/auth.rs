use phoenix_api::rest::auth::LoginMfaType;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct MfaOptions {
    pub totp: bool,
    pub sms: bool,
    pub backup: bool,
    pub webauthn: bool,
}

impl MfaOptions {
    pub fn methods(self) -> Vec<MfaMethod> {
        [(self.webauthn, MfaMethod::Webauthn), (self.totp, MfaMethod::Totp), (self.backup, MfaMethod::Backup), (self.sms, MfaMethod::Sms)]
            .into_iter()
            .filter_map(|(on, m)| on.then_some(m))
            .collect()
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WebauthnFailure {
    Unsupported,
    NoDevice,
    NoAnswer,
    NoAccess,
    NoCredential,
    PinRequired(Option<u8>),
    PinNotSet,
    PinInvalid(u8),
    PinBlocked,
    PinUnplug,
    Timeout,
    Cancelled,
    Other,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MfaMethod {
    Webauthn,
    Totp,
    Backup,
    Sms,
}

impl MfaMethod {
    pub fn api(self) -> LoginMfaType {
        match self {
            Self::Webauthn => LoginMfaType::Webauthn,
            Self::Totp => LoginMfaType::Totp,
            Self::Backup => LoginMfaType::Backup,
            Self::Sms => LoginMfaType::Sms,
        }
    }

    pub fn choice_key(self) -> &'static str {
        match self {
            Self::Webauthn => "login_mfa.choice_webauthn",
            Self::Totp => "login_mfa.choice_totp",
            Self::Backup => "login_mfa.choice_backup",
            Self::Sms => "login_mfa.choice_sms",
        }
    }

    pub fn slide(self) -> MfaSlide {
        match self {
            Self::Webauthn => MfaSlide::Webauthn,
            Self::Totp => MfaSlide::Totp,
            Self::Backup => MfaSlide::Backup,
            Self::Sms => MfaSlide::Sms,
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum MfaSlide {
    #[default]
    Select,
    Webauthn,
    KeyPin,
    Totp,
    Sms,
    Backup,
    BackupAck,
}

impl MfaSlide {
    pub fn max_len(self) -> Option<usize> {
        match self {
            Self::KeyPin => Some(63),
            Self::Totp => Some(6),
            Self::Sms => Some(10),
            Self::BackupAck => Some(11),
            _ => None,
        }
    }

    pub fn has_input(self) -> bool {
        self.max_len().is_some()
    }

    pub fn placeholder_key(self) -> &'static str {
        match self {
            Self::BackupAck => "login_mfa.backup_placeholder",
            Self::KeyPin => "login_mfa.key_pin_label",
            _ => "login_mfa.code_placeholder",
        }
    }

    pub fn label_key(self) -> &'static str {
        match self {
            Self::BackupAck => "login_mfa.backup_label",
            Self::KeyPin => "login_mfa.key_pin_label",
            _ => "login_mfa.code_label",
        }
    }

    pub fn can_submit(self, code: &str) -> bool {
        let n = code.encode_utf16().count();
        match self {
            Self::KeyPin => code.chars().count() >= 4 && code.len() <= 63,
            Self::Totp | Self::Sms => n == 6,
            Self::BackupAck => n >= 8,
            _ => false,
        }
    }

    pub fn payload(self, code: &str) -> Option<(MfaMethod, String)> {
        if !self.can_submit(code) {
            return None;
        }
        match self {
            Self::Totp => Some((MfaMethod::Totp, code.to_owned())),
            Self::Sms => Some((MfaMethod::Sms, code.to_owned())),
            Self::BackupAck => Some((MfaMethod::Backup, code.replace('-', ""))),
            _ => None,
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum RemoteAuthUpdate {
    Qr(String),
    Scanned { username: String, avatar: String },
    Ended(Option<String>),
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct RegisterRequest {
    pub email: String,
    pub username: String,
    pub global_name: String,
    pub password: String,
    pub date_of_birth: String,
    pub consent: bool,
    pub promotional_email_opt_in: Option<bool>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum RegisterFailure {
    Fields(Vec<(String, String)>),
    Message(String),
    RetryAfter(u64),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum BirthdayFailure {
    Underage(String),
    Message(String),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PromoEmailOptIn {
    pub required: bool,
    pub pre_checked: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct LocationMetadata {
    pub consent_required: bool,
    pub minimum_age: Option<u32>,
    pub promo_email: Option<PromoEmailOptIn>,
}

impl Default for LocationMetadata {
    fn default() -> Self {
        Self { consent_required: true, minimum_age: None, promo_email: None }
    }
}
