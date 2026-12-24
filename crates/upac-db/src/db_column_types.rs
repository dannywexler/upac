use std::time::Duration;

use jiff::Timestamp;

use crate::welds_extras::numeric_newtype_column;

numeric_newtype_column!(Ymdh, i32);

pub const YMDH_MAX: Ymdh = Ymdh(i32::MAX);
pub const YMDH_MIN: Ymdh = Ymdh(0);

impl Ymdh {
    pub fn now() -> Self {
        Timestamp::now().into()
    }

    pub fn offset_hours(self, hours: i32) -> Self {
        let ts: Timestamp = self.into();
        let new_ts_res = if hours > 0 {
            ts.checked_add(Duration::from_hours(hours as u64))
                .unwrap_or_else(|_| YMDH_MAX.into())
        } else {
            ts.checked_sub(Duration::from_hours((-hours) as u64))
                .unwrap_or_else(|_| YMDH_MIN.into())
        };
        new_ts_res.into()
    }

    pub fn offset_days(self, days: i32) -> Self {
        self.offset_hours(days * 24)
    }
}

impl From<Timestamp> for Ymdh {
    fn from(value: Timestamp) -> Self {
        let i32 = value.to_string().replace("-", "").replace("T", "")[0..10]
            .parse::<i32>()
            .expect("Must be able to parse as i32");
        Ymdh(i32)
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
