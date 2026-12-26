#[allow(clippy::all, warnings)]
pub mod assetsCatalogGenerated;
pub mod binCodec;
pub mod cadRpc;
#[allow(clippy::all, warnings)]
pub mod cadRpcGenerated;
pub mod cadm;
pub mod computeDto;
pub mod computeRpc;
#[allow(clippy::all, warnings)]
pub mod computeRpcGenerated;
pub mod engineRpc;
#[allow(clippy::all, warnings)]
pub mod engineRpcGenerated;
pub mod rpc;

pub(crate) fn optStr<'a>(
    fbb: &mut flatbuffers::FlatBufferBuilder<'a>,
    s: &str,
) -> Option<flatbuffers::WIPOffset<&'a str>> {
    if s.is_empty() { None } else { Some(fbb.create_string(s)) }
}

pub(crate) fn readStrVec(
    v: Option<flatbuffers::Vector<'_, flatbuffers::ForwardsUOffset<&str>>>,
) -> Vec<String> {
    v.map(|it| it.iter().map(|s| s.to_string()).collect()).unwrap_or_default()
}
