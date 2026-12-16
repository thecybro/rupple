//! Versioned on-disk encoding for language-level crate interfaces.
//!
//! This codec stores only source-level paths and Rupple signatures. Backend
//! linkage data is a separate target-specific artifact.

use rupple_c_codegen::{CLinkageFunction, CLinkageMetadata};
use rupple_frontend::{CrateIdentity, CrateInterface, InterfaceError, InterfaceFunction, Type};

const MAGIC: &[u8; 8] = b"RUPPLEIF";
const FORMAT_VERSION: u16 = 2;
const C_LINKAGE_MAGIC: &[u8; 8] = b"RUPPLECL";
const C_LINKAGE_VERSION: u16 = 1;
const DEPENDENCY_MAGIC: &[u8; 8] = b"RUPPLEDP";
const DEPENDENCY_VERSION: u16 = 1;

/// A failure while reading or writing a Rupple interface metadata file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MetadataError {
    InvalidMagic,
    UnsupportedVersion(u16),
    Truncated,
    InvalidUtf8,
    LengthTooLarge,
    InvalidTypeTag(u8),
    TrailingBytes,
    InvalidInterface(InterfaceError),
    UnsupportedType(Type),
    InvalidCLinkage,
    InvalidDependencyMetadata,
}

/// Encode one checked interface as a deterministic, versioned byte sequence.
pub fn encode_interface(interface: &CrateInterface) -> Result<Vec<u8>, MetadataError> {
    let mut output = Vec::new();
    output.extend_from_slice(MAGIC);
    output.extend_from_slice(&FORMAT_VERSION.to_le_bytes());
    write_string(&mut output, interface.identity().name())?;
    write_string(&mut output, interface.identity().disambiguator())?;
    write_count(&mut output, interface.functions().len())?;

    for function in interface.functions() {
        write_count(&mut output, function.path().len())?;
        for segment in function.path() {
            write_string(&mut output, segment)?;
        }
        write_count(&mut output, function.parameters().len())?;
        for parameter in function.parameters() {
            output.push(encode_type(*parameter)?);
        }
        output.push(encode_type(function.return_type())?);
    }

    Ok(output)
}

/// Decode and validate one metadata byte sequence.
pub fn decode_interface(bytes: &[u8]) -> Result<CrateInterface, MetadataError> {
    let mut reader = Reader::new(bytes);
    if reader.read_exact(MAGIC.len())? != MAGIC {
        return Err(MetadataError::InvalidMagic);
    }
    let version = reader.read_u16()?;
    if version != FORMAT_VERSION {
        return Err(MetadataError::UnsupportedVersion(version));
    }

    let identity = CrateIdentity::new(reader.read_string()?, reader.read_string()?)
        .map_err(MetadataError::InvalidInterface)?;
    let function_count = reader.read_count(14)?;
    let mut functions = Vec::new();

    for _ in 0..function_count {
        let path_count = reader.read_count(5)?;
        let mut path = Vec::new();
        for _ in 0..path_count {
            path.push(reader.read_string()?);
        }

        let parameter_count = reader.read_count(1)?;
        let mut parameters = Vec::new();
        for _ in 0..parameter_count {
            parameters.push(decode_type(reader.read_u8()?)?);
        }
        let return_type = decode_type(reader.read_u8()?)?;
        functions.push(InterfaceFunction::new(path, parameters, return_type));
    }

    if !reader.is_at_end() {
        return Err(MetadataError::TrailingBytes);
    }

    CrateInterface::new(identity, functions).map_err(MetadataError::InvalidInterface)
}

/// Encode the stable identities of crates this compiled crate requires.
///
/// These identities let a downstream driver reconstruct the dependency closure
/// without exposing backend symbols in the language interface.
pub fn encode_dependencies(dependencies: &[CrateIdentity]) -> Result<Vec<u8>, MetadataError> {
    let mut output = Vec::new();
    output.extend_from_slice(DEPENDENCY_MAGIC);
    output.extend_from_slice(&DEPENDENCY_VERSION.to_le_bytes());
    write_count(&mut output, dependencies.len())?;
    for identity in dependencies {
        write_string(&mut output, identity.name())?;
        write_string(&mut output, identity.disambiguator())?;
    }
    Ok(output)
}

/// Decode and validate the dependency identities required by a compiled crate.
pub fn decode_dependencies(bytes: &[u8]) -> Result<Vec<CrateIdentity>, MetadataError> {
    let mut reader = Reader::new(bytes);
    if reader.read_exact(DEPENDENCY_MAGIC.len())? != DEPENDENCY_MAGIC {
        return Err(MetadataError::InvalidMagic);
    }
    let version = reader.read_u16()?;
    if version != DEPENDENCY_VERSION {
        return Err(MetadataError::UnsupportedVersion(version));
    }
    let count = reader.read_count(8)?;
    let mut dependencies = Vec::with_capacity(count);
    for _ in 0..count {
        let identity = CrateIdentity::new(reader.read_string()?, reader.read_string()?)
            .map_err(MetadataError::InvalidInterface)?;
        if dependencies.contains(&identity) {
            return Err(MetadataError::InvalidDependencyMetadata);
        }
        dependencies.push(identity);
    }
    if !reader.is_at_end() {
        return Err(MetadataError::TrailingBytes);
    }
    Ok(dependencies)
}

/// Encode C backend symbol mappings separately from the language interface.
pub fn encode_c_linkage(linkage: &CLinkageMetadata) -> Result<Vec<u8>, MetadataError> {
    let mut output = Vec::new();
    output.extend_from_slice(C_LINKAGE_MAGIC);
    output.extend_from_slice(&C_LINKAGE_VERSION.to_le_bytes());
    write_string(&mut output, linkage.identity.name())?;
    write_string(&mut output, linkage.identity.disambiguator())?;
    write_count(&mut output, linkage.functions.len())?;
    for function in linkage.functions.iter() {
        write_count(&mut output, function.path.len())?;
        for segment in function.path.iter() {
            write_string(&mut output, segment)?;
        }
        write_string(&mut output, &function.symbol)?;
    }
    Ok(output)
}

/// Decode one C-backend linkage artifact; pairing with an interface is validated separately.
pub fn decode_c_linkage(bytes: &[u8]) -> Result<CLinkageMetadata, MetadataError> {
    let mut reader = Reader::new(bytes);
    if reader.read_exact(C_LINKAGE_MAGIC.len())? != C_LINKAGE_MAGIC {
        return Err(MetadataError::InvalidMagic);
    }
    let version = reader.read_u16()?;
    if version != C_LINKAGE_VERSION {
        return Err(MetadataError::UnsupportedVersion(version));
    }
    let identity = CrateIdentity::new(reader.read_string()?, reader.read_string()?)
        .map_err(MetadataError::InvalidInterface)?;
    
    let function_count = reader.read_count(12)?;
    let mut functions = Vec::with_capacity(function_count);
    
    for _ in 0..function_count {
        let path_count = reader.read_count(8)?;
        if path_count == 0 {
            return Err(MetadataError::InvalidCLinkage);
        }
        let mut path = Vec::with_capacity(path_count);
        for _ in 0..path_count {
            path.push(reader.read_string()?);
        }
        let symbol = reader.read_string()?;
        if path.iter().any(String::is_empty) || !is_c_identifier(&symbol) {
            return Err(MetadataError::InvalidCLinkage);
        }
        functions.push(CLinkageFunction {
            path: path.into_boxed_slice(),
            symbol,
        });
    }
    if !reader.is_at_end() {
        return Err(MetadataError::TrailingBytes);
    }
    let mut seen_paths = std::collections::HashSet::with_capacity(functions.len());
    let mut seen_symbols = std::collections::HashSet::with_capacity(functions.len());
    if functions.iter().any(|function| {
        !seen_paths.insert(function.path.clone()) || !seen_symbols.insert(function.symbol.clone())
    }) {
        return Err(MetadataError::InvalidCLinkage);
    }
    Ok(CLinkageMetadata {
        identity,
        functions: functions.into_boxed_slice(),
    })
}

fn is_c_identifier(value: &str) -> bool {
    let mut bytes = value.bytes();
    matches!(bytes.next(), Some(b'A'..=b'Z' | b'a'..=b'z' | b'_'))
        && bytes.all(|byte| byte.is_ascii_alphanumeric() || byte == b'_')
}

fn write_count(output: &mut Vec<u8>, count: usize) -> Result<(), MetadataError> {
    let count = u32::try_from(count).map_err(|_| MetadataError::LengthTooLarge)?;
    output.extend_from_slice(&count.to_le_bytes());
    Ok(())
}

fn write_string(output: &mut Vec<u8>, value: &str) -> Result<(), MetadataError> {
    write_count(output, value.len())?;
    output.extend_from_slice(value.as_bytes());
    Ok(())
}

fn encode_type(ty: Type) -> Result<u8, MetadataError> {
    match ty {
        Type::Int => Ok(1),
        Type::Bool => Ok(2),
        Type::Unit => Ok(3),
        _ => Err(MetadataError::UnsupportedType(ty)),
    }
}

fn decode_type(tag: u8) -> Result<Type, MetadataError> {
    match tag {
        1 => Ok(Type::Int),
        2 => Ok(Type::Bool),
        3 => Ok(Type::Unit),
        other => Err(MetadataError::InvalidTypeTag(other)),
    }
}

struct Reader<'a> {
    bytes: &'a [u8],
    position: usize,
}

impl<'a> Reader<'a> {
    fn new(bytes: &'a [u8]) -> Self {
        Self { bytes, position: 0 }
    }

    /// Reads the bytes from current position to `length` position afterwards
    /// and the moves our position by `length` indicating we read upto that
    fn read_exact(&mut self, length: usize) -> Result<&'a [u8], MetadataError> {
        let end = self
            .position
            .checked_add(length)
            .ok_or(MetadataError::Truncated)?;
        let value = self
            .bytes
            .get(self.position..end)
            .ok_or(MetadataError::Truncated)?;
        self.position = end;
        Ok(value)
    }

    /// Reads 1 byte
    fn read_u8(&mut self) -> Result<u8, MetadataError> {
        Ok(self.read_exact(1)?[0])
    }

    /// Reads 2 bytes
    fn read_u16(&mut self) -> Result<u16, MetadataError> {
        let bytes = self.read_exact(2)?;
        Ok(u16::from_le_bytes([bytes[0], bytes[1]]))
    }

    /// Reads 4 bytes
    fn read_u32(&mut self) -> Result<u32, MetadataError> {
        let bytes = self.read_exact(4)?;
        Ok(u32::from_le_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]))
    }

    /// Bound collection allocation by the minimum encoded size of each element.
    /// Aka how many bytes are left to count
    fn read_count(&mut self, minimum_item_size: usize) -> Result<usize, MetadataError> {
        let count = self.read_u32()? as usize;
        if count > self.bytes.len().saturating_sub(self.position) / minimum_item_size {
            return Err(MetadataError::Truncated);
        }
        Ok(count)
    }

    fn read_string(&mut self) -> Result<String, MetadataError> {
        let length = self.read_u32()? as usize;
        let bytes = self.read_exact(length)?;
        String::from_utf8(bytes.to_vec()).map_err(|_| MetadataError::InvalidUtf8)
    }

    fn is_at_end(&self) -> bool {
        self.position == self.bytes.len()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_interface() -> CrateInterface {
        CrateInterface::new(
            CrateIdentity::new("numbers", "package-v1").unwrap(),
            vec![InterfaceFunction::new(
                vec!["math".to_owned(), "add".to_owned()],
                vec![Type::Int, Type::Int],
                Type::Int,
            )],
        )
        .unwrap()
    }

    #[test]
    fn round_trips_crate_identity_and_language_signatures() {
        let interface = sample_interface();
        let bytes = encode_interface(&interface).unwrap();

        assert_eq!(decode_interface(&bytes).unwrap(), interface);
    }

    #[test]
    fn round_trips_c_linkage_separately_from_language_interface() {
        let linkage = CLinkageMetadata {
            identity: CrateIdentity::new("numbers", "package-v1").unwrap(),
            functions: vec![CLinkageFunction {
                path: vec!["math".to_owned(), "add".to_owned()].into_boxed_slice(),
                symbol: "rpl_numbers_math_add".to_owned(),
            }]
            .into_boxed_slice(),
        };
        let bytes = encode_c_linkage(&linkage).unwrap();
        assert_eq!(decode_c_linkage(&bytes).unwrap(), linkage);
    }

    #[test]
    fn round_trips_required_crate_identities() {
        let dependencies = vec![
            CrateIdentity::new("std", "rupple-std-v1").unwrap(),
            CrateIdentity::new("core", "rupple-core-v1").unwrap(),
        ];
        let bytes = encode_dependencies(&dependencies).unwrap();
        assert_eq!(decode_dependencies(&bytes).unwrap(), dependencies);
    }

    #[test]
    fn rejects_truncated_and_trailing_metadata() {
        let bytes = encode_interface(&sample_interface()).unwrap();

        assert_eq!(
            decode_interface(&bytes[..bytes.len() - 1]),
            Err(MetadataError::Truncated)
        );
        let mut with_trailing_byte = bytes;
        with_trailing_byte.push(0);
        assert_eq!(
            decode_interface(&with_trailing_byte),
            Err(MetadataError::TrailingBytes)
        );
    }
}
