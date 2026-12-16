use jiff::{SignedDuration, Timestamp};

use crate::welds_extras::numeric_newtype_column;

numeric_newtype_column!(Ymdh, i32);

impl Ymdh {
    pub fn now() -> Self {
        Timestamp::now().into()
    }

    pub fn offset_hours(self, hours: i8) -> Self {
        let ts: Timestamp = self.into();
        let dur = SignedDuration::from_hours(hours as i64);
        let new_ts_res = if hours > 0 {
            ts.checked_add(dur)
        } else {
            ts.checked_sub(dur)
        };
        new_ts_res
            .expect("Should be impossible to overflow since only adding/subtracting i8")
            .into()
    }
}

impl From<Timestamp> for Ymdh {
    fn from(value: Timestamp) -> Self {
        Ymdh(
            value.to_string().replace("-", "").replace("T", "")[0..10]
                .parse::<i32>()
                .expect("Must be able to parse as i32"),
        )
    }
}

impl From<Ymdh> for Timestamp {
    fn from(value: Ymdh) -> Self {
        let stringified = value.0.to_string();
        let year = &stringified[0..4];
        let month = &stringified[4..6];
        let day = &stringified[6..8];
        let hour = &stringified[8..10];
        format!("{year}-{month}-{day}T{hour}:00:00Z")
            .parse()
            .expect("Must be able to parse Ymdh string into Timestamp")
    }
}

#[cfg(test)]
mod test {
    use jiff::Timestamp;

    use crate::db_column_types::Ymdh;

    #[test]
    fn timestamp_to_ymdh() {
        let now = Timestamp::now();
        println!("Now Timestamp: {now}");
        let ymdh: Ymdh = now.into();
        println!("Now Ymdh: {ymdh}");
    }

    #[test]
    fn ymdh_to_timestamp() {
        let now_ymdh = Ymdh::now();
        println!("Now Ymdh: {now_ymdh}");
        let as_timestamp: Timestamp = now_ymdh.into();
        println!("Now Timestamp: {as_timestamp}");
    }
}
