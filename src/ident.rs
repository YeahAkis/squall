use std::fmt::{self, Display, Formatter};
use std::str::FromStr;

use anyhow::{anyhow, bail, Error, Result};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub struct Version {
    pub major: u32,
    pub minor: u32,
    pub patch: u32,
}

#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub struct PackageId(pub String);

#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub struct VersionId {
    pub package: PackageId,
    pub version: Version,
}

impl FromStr for Version {
    type Err = Error;

    fn from_str(text: &str) -> Result<Version> {
        let mut parts = text.split('.');
        let mut next = |label: &str| -> Result<u32> {
            let part = parts
                .next()
                .ok_or_else(|| anyhow!("version {text:?} is missing the {label} number"))?;
            part.parse::<u32>()
                .map_err(|_| anyhow!("version {text:?} has an invalid {label} number"))
        };
        let version = Version {
            major: next("major")?,
            minor: next("minor")?,
            patch: next("patch")?,
        };
        if parts.next().is_some() {
            bail!("version {text:?} has more than three numbers");
        }
        Ok(version)
    }
}

impl Display for Version {
    fn fmt(&self, formatter: &mut Formatter<'_>) -> fmt::Result {
        write!(formatter, "{}.{}.{}", self.major, self.minor, self.patch)
    }
}

impl PackageId {
    pub fn owner(&self) -> &str {
        self.0.split_once('-').map_or("", |(owner, _)| owner)
    }

    pub fn name(&self) -> &str {
        self.0.split_once('-').map_or(&self.0, |(_, name)| name)
    }
}

impl Display for PackageId {
    fn fmt(&self, formatter: &mut Formatter<'_>) -> fmt::Result {
        formatter.write_str(&self.0)
    }
}

impl FromStr for VersionId {
    type Err = Error;

    fn from_str(text: &str) -> Result<VersionId> {
        let (package, version) = text
            .rsplit_once('-')
            .ok_or_else(|| anyhow!("{text:?} is not in the form Author-Name-1.2.3"))?;
        match package.split_once('-') {
            Some((owner, name)) if !owner.is_empty() && !name.is_empty() => {}
            _ => bail!("{text:?} is not in the form Author-Name-1.2.3"),
        }
        Ok(VersionId {
            package: PackageId(package.to_string()),
            version: version.parse()?,
        })
    }
}

impl Display for VersionId {
    fn fmt(&self, formatter: &mut Formatter<'_>) -> fmt::Result {
        write!(formatter, "{}-{}", self.package, self.version)
    }
}
