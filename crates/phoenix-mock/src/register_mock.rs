use phoenix_backend::types::auth::{LocationMetadata, PromoEmailOptIn, RegisterFailure, RegisterRequest};

pub const MINIMUM_AGE: u32 = 13;
pub const TAKEN_USERNAME: &str = "taken";
pub const TAKEN_EMAIL: &str = "taken@phoenix.demo";
pub const SLOW_EMAIL: &str = "slow@phoenix.demo";
pub const BIRTHDAY_EMAIL: &str = "birthday@phoenix.demo";

pub fn location_metadata() -> LocationMetadata {
    LocationMetadata { consent_required: true, minimum_age: Some(MINIMUM_AGE), promo_email: Some(PromoEmailOptIn { required: true, pre_checked: false }) }
}

fn age(dob: chrono::NaiveDate, today: chrono::NaiveDate) -> i32 {
    use chrono::Datelike as _;
    let mut years = today.year() - dob.year();
    if (today.month(), today.day()) < (dob.month(), dob.day()) {
        years -= 1;
    }
    years
}

pub fn birthday_ok(date_of_birth: &str, today: chrono::NaiveDate) -> bool {
    chrono::NaiveDate::parse_from_str(date_of_birth, "%Y-%m-%d").is_ok_and(|dob| age(dob, today) >= MINIMUM_AGE as i32)
}

pub fn check(req: &RegisterRequest, today: chrono::NaiveDate) -> Option<RegisterFailure> {
    let Ok(dob) = chrono::NaiveDate::parse_from_str(&req.date_of_birth, "%Y-%m-%d") else {
        return Some(RegisterFailure::Fields(vec![("date_of_birth".into(), "Invalid date of birth.".into())]));
    };
    if age(dob, today) < MINIMUM_AGE as i32 {
        return Some(RegisterFailure::Fields(vec![("date_of_birth".into(), "You need to be 13 or older in order to use Discord.".into())]));
    }
    if req.email == SLOW_EMAIL {
        return Some(RegisterFailure::RetryAfter(5));
    }
    let mut fields = Vec::new();
    if req.email == TAKEN_EMAIL {
        fields.push(("email".into(), "Email is already registered.".into()));
    }
    if req.username == TAKEN_USERNAME {
        fields.push(("username".into(), "Username is unavailable. Try adding numbers, letters, underscores _ , or periods.".into()));
    }
    if req.password.chars().count() < 8 {
        fields.push(("password".into(), "Must be between 8 and 72 in length.".into()));
    }
    (!fields.is_empty()).then_some(RegisterFailure::Fields(fields))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn req(dob: &str) -> RegisterRequest {
        RegisterRequest { email: "new@phoenix.demo".into(), username: "newuser".into(), password: "correct horse".into(), date_of_birth: dob.into(), consent: true, ..Default::default() }
    }

    #[test]
    fn underage_birthdays_are_refused_on_the_date_of_birth_field() {
        let today = chrono::NaiveDate::from_ymd_opt(2026, 12, 2).unwrap();
        assert!(matches!(check(&req("2013-12-03"), today), Some(RegisterFailure::Fields(f)) if f[0].0 == "date_of_birth"));
        assert_eq!(check(&req("2013-12-02"), today), None);
        assert_eq!(check(&req("1990-01-01"), today), None);
    }

    #[test]
    fn taken_names_and_short_passwords_come_back_as_field_errors() {
        let today = chrono::NaiveDate::from_ymd_opt(2026, 12, 2).unwrap();
        let mut r = req("1990-01-01");
        r.username = TAKEN_USERNAME.into();
        r.email = TAKEN_EMAIL.into();
        r.password = "short".into();
        let Some(RegisterFailure::Fields(f)) = check(&r, today) else { panic!() };
        assert_eq!(f.iter().map(|(k, _)| k.as_str()).collect::<Vec<_>>(), ["email", "username", "password"]);
        r.email = SLOW_EMAIL.into();
        assert_eq!(check(&r, today), Some(RegisterFailure::RetryAfter(5)));
    }

    #[test]
    fn the_birthday_gate_accepts_adults_only() {
        let today = chrono::NaiveDate::from_ymd_opt(2026, 12, 2).unwrap();
        assert!(birthday_ok("1990-01-01", today));
        assert!(birthday_ok("2013-12-02", today));
        assert!(!birthday_ok("2013-12-03", today));
        assert!(!birthday_ok("garbage", today));
    }
}
