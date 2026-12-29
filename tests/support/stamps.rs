//! The three fake stamps of the rows: the right one, none, and one for another connection.

use fs_connection_local::Signed;
use fs_core_module::run::Mint;
use fs_core_value::ModuleName;

/// The stamp of the fake rule: the bytes are the id of the connection.
pub struct Stamper;

impl Mint for Stamper {
    fn mint(&self, connection: &[u8; 16], _: &ModuleName) -> Option<Signed> {
        Some(Signed {
            bytes: connection.to_vec(),
            signature: [0; 64],
        })
    }
}

/// Gives no stamp.
pub struct NoStamp;

impl Mint for NoStamp {
    fn mint(&self, _: &[u8; 16], _: &ModuleName) -> Option<Signed> {
        None
    }
}

/// Gives a stamp for another connection.
pub struct WrongStamp;

impl Mint for WrongStamp {
    fn mint(&self, _: &[u8; 16], _: &ModuleName) -> Option<Signed> {
        Some(Signed {
            bytes: vec![0xEE; 16],
            signature: [0; 64],
        })
    }
}
