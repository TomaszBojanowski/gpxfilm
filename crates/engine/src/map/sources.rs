// SPDX-License-Identifier: GPL-3.0-or-later

// The map backgrounds made of tiles: where they come from, how deep they
// go and whom to credit.

use super::countries::countries;
use crate::view::View;

pub(super) const TERRAIN_CREDIT: &str = "Terrain: Mapterhorn";
pub(super) const SATELLITE_CREDIT: &str = "Imagery: EOxCloudless, cloudless.eox.at, EOX, CC BY 4.0 (modified Copernicus Sentinel data 2016), edited";
// The deepest level of a map the user names.
const OWN_MAX_ZOOM: u8 = 19;

// The west, the south, the east and the north edge of a land, in degrees.
type Coverage = [f64; 4];

// A server of tiles, or of pictures of any piece of the map (WMS).
#[derive(Clone)]
pub(super) struct Source {
    // Where a tile is, as tiles::tile_url reads it.
    pub(super) url: String,
    pub(super) max_zoom: u8,
    pub(super) credit: String,
    // The land it covers, when that is known.
    coverage: Option<Coverage>,
}

impl Source {
    pub(super) fn is_wms(&self) -> bool {
        self.url.contains("{bbox}")
    }

    pub(super) fn reaches(&self, view: &View) -> bool {
        let Some([west, south, east, north]) = self.coverage else {
            return true;
        };
        let (north_west, south_east) = view.corners();
        let (top, left) = view.projection.position_deg(north_west);
        let (bottom, right) = view.projection.position_deg(south_east);
        west <= right && left <= east && south <= top && bottom <= north
    }
}

pub(super) fn topo() -> Source {
    Source {
        url: "https://{s}.tile.opentopomap.org/{z}/{x}/{y}.png".into(),
        max_zoom: 17,
        credit: "Map: © OpenStreetMap (ODbL), SRTM; style © OpenTopoMap (CC-BY-SA), edited".into(),
        coverage: None,
    }
}

pub(super) fn satellite() -> Source {
    Source {
        url: "https://tiles.maps.eox.at/wmts/1.0.0/s2cloudless_3857/default/g/{z}/{y}/{x}.jpg"
            .into(),
        max_zoom: 14,
        credit: format!("{SATELLITE_CREDIT}. {TERRAIN_CREDIT}. Trails: © OpenStreetMap (ODbL)"),
        coverage: None,
    }
}

// A map whose address the user gave.
pub(super) fn own(url: &str) -> Source {
    Source {
        url: url.into(),
        max_zoom: OWN_MAX_ZOOM,
        credit: format!("Map: user-supplied background. {TERRAIN_CREDIT}"),
        coverage: None,
    }
}

// The aerial photos of a country, in the order to ask for them; none when
// the country publishes none.
pub(super) fn aerial(country: &str) -> Vec<Source> {
    // Liechtenstein is on the map of Switzerland.
    let country = if country == "LI" { "CH" } else { country };
    AERIAL
        .iter()
        .filter(|source| source.country == country)
        .map(Aerial::source)
        .collect()
}

// The aerial photos of the countries at some of the places, without those
// of `own`.
pub(super) fn aerial_near(places: &[(f64, f64)], own: &[Source]) -> Vec<Source> {
    let mut near: Vec<Source> = Vec::new();
    if places.is_empty() {
        return near;
    }
    for country in countries() {
        let mut photos = aerial(&country.code);
        // Two countries can be on the same photos.
        photos.retain(|photo| own.iter().chain(&near).all(|other| other.url != photo.url));
        if !photos.is_empty() && places.iter().any(|place| country.is_near(*place)) {
            near.extend(photos);
        }
    }
    near
}

impl Aerial {
    // Some want the year their photos were taken from the server, and most
    // want a changed photo to be called so: the film darkens them and draws
    // on them.
    pub(super) fn credit(&self) -> String {
        let year = jiff::ZonedDateTime::now().year().to_string();
        format!("{}, edited", self.credit.replace("{year}", &year))
    }

    pub(super) fn source(&self) -> Source {
        let url = match self.address {
            Address::Tiles(url) => url.to_owned(),
            Address::Wms {
                server,
                layers,
                style,
            } => {
                let join = if server.contains('?') { '&' } else { '?' };
                format!(
                    "{server}{join}LAYERS={layers}&STYLES={style}&CRS={{proj}}&BBOX={{bbox}}&FORMAT=image/jpeg&WIDTH={{width}}&HEIGHT={{height}}&VERSION=1.3.0&SERVICE=WMS&REQUEST=GetMap"
                )
            }
        };
        Source {
            url,
            max_zoom: self.max_zoom,
            credit: self.credit(),
            coverage: self.coverage,
        }
    }
}

// Aerial photos a country publishes as open data.
pub(super) struct Aerial {
    pub(super) country: &'static str,
    address: Address,
    max_zoom: u8,
    // The words the owner asks for (THIRD-PARTY-LICENSES.md says where), with
    // {year} for the current one.
    credit: &'static str,
    coverage: Option<Coverage>,
    // A place it covers (latitude, longitude), for checking whether it answers.
    pub(super) probe: (f64, f64),
}

enum Address {
    Tiles(&'static str),
    Wms {
        server: &'static str,
        layers: &'static str,
        style: &'static str,
    },
}

// The order matters: the first source that covers the middle of the frame
// is the base, and the next ones fill its holes.
pub(super) const AERIAL: &[Aerial] = &[
    Aerial {
        country: "PL",
        address: Address::Tiles(
            "https://mapy.geoportal.gov.pl/wss/service/PZGIK/ORTO/WMTS/StandardResolution?SERVICE=WMTS&REQUEST=GetTile&VERSION=1.0.0&LAYER=ORTOFOTOMAPA&STYLE=default&FORMAT=image/jpeg&tileMatrixSet=EPSG:3857&tileMatrix=EPSG:3857:{z}&tileRow={y}&tileCol={x}",
        ),
        max_zoom: 19,
        credit: "Orthophotomap: Główny Urząd Geodezji i Kartografii, geoportal.gov.pl",
        coverage: None,
        probe: (54.44, 18.56),
    },
    Aerial {
        country: "IT",
        address: Address::Wms {
            server: "https://geoservices.buergernetz.bz.it/mapproxy/p_bz-Orthoimagery/wms",
            layers: "Aerial-2023-RGB",
            style: "",
        },
        max_zoom: 19,
        credit: "Ortofoto 2023: © Provincia Autonoma di Bolzano – Alto Adige, CC BY 4.0",
        coverage: Some([10.38, 46.21, 12.48, 47.1]),
        probe: (46.62, 12.3),
    },
    Aerial {
        country: "IT",
        address: Address::Wms {
            server: "https://siat.provincia.tn.it/geoserver/stem/ecw-rgb-2015/wms",
            layers: "ecw-rgb-2015",
            style: "",
        },
        max_zoom: 19,
        credit: "Ortofoto Digitale 2015 – PAT: Ufficio Sistemi Informativi – Servizio Geologico (Provincia Autonoma di Trento), CC BY 4.0",
        coverage: Some([10.44, 45.66, 11.97, 46.54]),
        probe: (46.07, 11.12),
    },
    Aerial {
        country: "DE",
        address: Address::Wms {
            server: "https://geoservices.bayern.de/od/wms/dop/v1/dop20",
            layers: "by_dop20c",
            style: "",
        },
        max_zoom: 19,
        credit: "Datenquelle: Bayerische Vermessungsverwaltung – www.geodaten.bayern.de, CC BY 4.0",
        coverage: Some([8.97, 47.27, 13.84, 50.57]),
        probe: (47.42, 10.98),
    },
    Aerial {
        country: "DE",
        address: Address::Wms {
            server: "https://owsproxy.lgl-bw.de/owsproxy/ows/WMS_LGL-BW_ATKIS_DOP_20_C",
            layers: "IMAGES_DOP_20_RGB",
            style: "",
        },
        max_zoom: 19,
        credit: "Datenquelle: LGL ({year}), www.lgl-bw.de, dl-de/by-2-0",
        coverage: Some([7.5, 47.53, 10.5, 49.8]),
        probe: (48.78, 9.18),
    },
    Aerial {
        country: "DE",
        address: Address::Wms {
            server: "https://www.wms.nrw.de/geobasis/wms_nw_dop",
            layers: "nw_dop_rgb",
            style: "default",
        },
        max_zoom: 19,
        credit: "Luftbild: © Geobasis NRW",
        coverage: Some([5.86, 50.32, 9.47, 52.54]),
        probe: (50.94, 6.96),
    },
    Aerial {
        country: "DE",
        address: Address::Wms {
            server: "https://www.gds-srv.hessen.de/cgi-bin/lika-services/ogc-free-images.ows",
            layers: "he_dop20_rgb",
            style: "default",
        },
        max_zoom: 19,
        credit: "Luftbild: © GeoBasis-DE / HVBG",
        coverage: Some([7.77, 49.39, 10.25, 51.66]),
        probe: (50.11, 8.68),
    },
    Aerial {
        country: "DE",
        address: Address::Wms {
            server: "https://geo4.service24.rlp.de/wms/rp_dop20.fcgi",
            layers: "rp_dop20",
            style: "",
        },
        max_zoom: 19,
        credit: "Luftbild: © GeoBasis-DE / LVermGeoRP ({year}), dl-de/by-2-0, www.lvermgeo.rlp.de",
        coverage: Some([6.11, 48.96, 8.51, 50.95]),
        probe: (50.0, 8.27),
    },
    Aerial {
        country: "DE",
        address: Address::Wms {
            server: "https://geoportal.saarland.de/freewms/truedop",
            layers: "sl_dop20_rgb",
            style: "",
        },
        max_zoom: 19,
        credit: "Luftbild: © GeoBasis DE/LVGL-SL ({year}), dl-de/by-2-0",
        coverage: Some([6.35, 49.1, 7.43, 49.65]),
        probe: (49.23, 7.0),
    },
    Aerial {
        country: "DE",
        address: Address::Wms {
            server: "https://geodienste.sachsen.de/wms_geosn_dop-rgb/guest",
            layers: "sn_dop_020",
            style: "",
        },
        max_zoom: 19,
        credit: "Quelle: GeoSN, dl-de/by-2-0",
        coverage: Some([11.86, 50.16, 15.06, 51.7]),
        probe: (51.05, 13.74),
    },
    Aerial {
        country: "DE",
        address: Address::Wms {
            server: "https://www.geoproxy.geoportal-th.de/geoproxy/services/DOP",
            layers: "th_dop",
            style: "",
        },
        max_zoom: 19,
        credit: "Luftbild: © GDI-Th, CC BY 4.0",
        coverage: Some([9.87, 50.2, 12.66, 51.65]),
        probe: (50.98, 11.03),
    },
    Aerial {
        country: "DE",
        address: Address::Wms {
            server: "https://www.geodatenportal.sachsen-anhalt.de/wss/service/ST_LVermGeo_DOP_WMS_OpenData/guest",
            layers: "lsa_lvermgeo_dop20_2",
            style: "",
        },
        max_zoom: 19,
        credit: "Luftbild: © GeoBasis-DE / LVermGeo ST, dl-de/by-2-0",
        coverage: Some([10.56, 50.93, 13.19, 53.05]),
        probe: (52.13, 11.63),
    },
    Aerial {
        country: "DE",
        address: Address::Wms {
            server: "https://isk.geobasis-bb.de/mapproxy/dop20c/service/wms",
            layers: "bebb_dop20c",
            style: "",
        },
        max_zoom: 19,
        credit: "Luftbild: © GeoBasis-DE/LGB, dl-de/by-2-0; © Geoportal Berlin, dl-de/by-2-0",
        coverage: Some([11.26, 51.35, 14.8, 53.57]),
        probe: (52.52, 13.4),
    },
    Aerial {
        country: "DE",
        address: Address::Wms {
            server: "https://geodienste.hamburg.de/wms_dop_zeitreihe_belaubt",
            layers: "dop_zeitreihe_belaubt",
            style: "",
        },
        max_zoom: 19,
        credit: "Luftbild: Freie und Hansestadt Hamburg, Landesbetrieb Geoinformation und Vermessung (LGV), dl-de/by-2-0",
        coverage: Some([8.4, 53.39, 10.34, 53.95]),
        probe: (53.55, 9.99),
    },
    Aerial {
        country: "DE",
        address: Address::Wms {
            server: "https://geodienste.bremen.de/wms_dop20_2023",
            layers: "DOP20_2023_HB",
            style: "",
        },
        max_zoom: 19,
        credit: "Luftbild: Landesamt GeoInformation Bremen, CC BY",
        coverage: Some([8.45, 53.0, 9.0, 53.62]),
        probe: (53.08, 8.8),
    },
    Aerial {
        country: "DE",
        address: Address::Wms {
            server: "https://opendata.lgln.niedersachsen.de/doorman/noauth/dop_wms",
            layers: "ni_dop20",
            style: "",
        },
        max_zoom: 19,
        credit: "Luftbild: LGLN ({year}), CC BY 4.0",
        coverage: Some([6.3, 51.29, 11.61, 54.24]),
        probe: (52.37, 9.73),
    },
    Aerial {
        country: "DE",
        address: Address::Wms {
            server: "https://dienste.gdi-sh.de/WMS_SH_DOP20col_OpenGBD",
            layers: "sh_dop20_rgb",
            style: "",
        },
        max_zoom: 19,
        credit: "Luftbild: © GeoBasis-DE/LVermGeo SH/CC BY 4.0",
        coverage: Some([7.86, 53.35, 11.33, 55.07]),
        probe: (54.32, 10.13),
    },
    Aerial {
        country: "DE",
        address: Address::Wms {
            server: "https://www.geodaten-mv.de/dienste/adv_dop",
            layers: "mv_dop",
            style: "",
        },
        max_zoom: 19,
        credit: "Luftbild: © GeoBasis-DE/M-V {year}, CC BY 4.0",
        coverage: Some([10.58, 53.1, 14.43, 54.7]),
        probe: (54.09, 12.13),
    },
    Aerial {
        country: "AT",
        address: Address::Tiles(
            "https://mapsneu.wien.gv.at/basemap/bmaporthofoto30cm/normal/google3857/{z}/{y}/{x}.jpeg",
        ),
        max_zoom: 19,
        credit: "Datenquelle: basemap.at, CC BY 4.0",
        coverage: None,
        probe: (47.07, 12.69),
    },
    Aerial {
        country: "CH",
        address: Address::Tiles(
            "https://wmts.geo.admin.ch/1.0.0/ch.swisstopo.swissimage/default/current/3857/{z}/{x}/{y}.jpeg",
        ),
        max_zoom: 19,
        credit: "Orthofoto: © swisstopo",
        coverage: None,
        probe: (46.02, 7.75),
    },
    Aerial {
        country: "FR",
        address: Address::Tiles(
            "https://data.geopf.fr/tms/1.0.0/ORTHOIMAGERY.ORTHOPHOTOS/{z}/{x}/{y}.jpeg",
        ),
        max_zoom: 19,
        credit: "Orthophoto: IGN – BD ORTHO, {year}, Licence Ouverte 2.0",
        coverage: None,
        probe: (45.92, 6.87),
    },
    Aerial {
        country: "ES",
        address: Address::Tiles("https://tms-pnoa-ma.idee.es/1.0.0/pnoa-ma/{z}/{x}/{-y}.jpeg"),
        max_zoom: 19,
        credit: "Obra derivada de PNOA, CC BY 4.0 scne.es",
        coverage: None,
        probe: (42.63, 0.66),
    },
    Aerial {
        country: "PT",
        address: Address::Wms {
            server: "https://cartografia.dgterritorio.gov.pt/wms/ortos2025",
            layers: "Ortos2025-RGB",
            style: "",
        },
        max_zoom: 19,
        credit: "Ortofotos 2025: Direção-Geral do Território",
        coverage: None,
        probe: (38.72, -9.14),
    },
    Aerial {
        country: "CZ",
        address: Address::Wms {
            server: "https://ags.cuzk.gov.cz/arcgis1/services/ORTOFOTO/MapServer/WMSServer",
            layers: "0",
            style: "",
        },
        max_zoom: 19,
        credit: "Ortofoto: ČÚZK, {year}, CC BY 4.0",
        coverage: None,
        probe: (50.74, 15.74),
    },
    Aerial {
        country: "SK",
        address: Address::Wms {
            server: "https://zbgisws.skgeodesy.sk/zbgis_ortofoto_wms/service.svc/get",
            layers: "1",
            style: "",
        },
        max_zoom: 19,
        credit: "Ortofotomozaika SR © GKÚ Bratislava, NLC, CC BY 4.0",
        coverage: None,
        probe: (49.16, 20.13),
    },
    Aerial {
        country: "LU",
        address: Address::Tiles(
            "https://wmts1.geoportail.lu/opendata/wmts/ortho_latest/GLOBAL_WEBMERCATOR_4_V3/{z}/{x}/{y}.jpeg",
        ),
        max_zoom: 19,
        credit: "Orthophoto: Administration du cadastre et de la topographie, CC0",
        coverage: None,
        probe: (49.61, 6.13),
    },
    Aerial {
        country: "NL",
        address: Address::Tiles(
            "https://service.pdok.nl/hwh/luchtfotorgb/wmts/v1_0?SERVICE=WMTS&REQUEST=GetTile&VERSION=1.0.0&LAYER=Actueel_orthoHR&STYLE=&FORMAT=image/jpeg&tileMatrixSet=OGC:1.0:GoogleMapsCompatible&tileMatrix={z}&tileRow={y}&tileCol={x}",
        ),
        max_zoom: 19,
        credit: "Luchtfoto: Beeldmateriaal.nl / Kadaster (PDOK), CC BY",
        coverage: None,
        probe: (52.09, 5.12),
    },
    Aerial {
        country: "BE",
        address: Address::Tiles(
            "https://geo.api.vlaanderen.be/OMWRGBMRVL/wmts?SERVICE=WMTS&REQUEST=GetTile&VERSION=1.0.0&LAYER=omwrgbmrvl&STYLE=&FORMAT=image/png&tileMatrixSet=GoogleMapsVL&tileMatrix={z}&tileRow={y}&tileCol={x}",
        ),
        max_zoom: 19,
        credit: "© Digitaal Vlaanderen - Luchtopnamen Vlaanderen",
        coverage: Some([2.5, 50.67, 5.93, 51.51]),
        probe: (51.05, 3.72),
    },
    Aerial {
        country: "BE",
        address: Address::Wms {
            server: "https://geoservices.wallonie.be/arcgis/services/IMAGERIE/ORTHO_LAST/MapServer/WmsServer",
            layers: "0",
            style: "",
        },
        max_zoom: 19,
        credit: "Source : Service public de Wallonie (SPW) - Orthophotos, CC BY 4.0",
        coverage: Some([2.8, 49.48, 6.42, 50.82]),
        probe: (50.46, 4.86),
    },
    Aerial {
        country: "EE",
        address: Address::Tiles("https://tiles.maaamet.ee/tm/tms/1.0.0/foto@GMC/{z}/{x}/{-y}.jpg"),
        max_zoom: 18,
        credit: "Orthophoto {year}: Republic of Estonia Land and Spatial Development Board",
        coverage: None,
        probe: (59.44, 24.75),
    },
    Aerial {
        country: "FI",
        address: Address::Tiles(
            "https://tiles.kartat.kapsi.fi/ortokuva?LAYERS=ortokuva&STYLES=&SRS={proj}&BBOX={bbox}&FORMAT=image/jpeg&WIDTH={width}&HEIGHT={height}&VERSION=1.1.1&SERVICE=WMS&REQUEST=GetMap",
        ),
        max_zoom: 19,
        credit: "Sisältää Maanmittauslaitoksen ortokuva-aineistoa {year}, CC BY 4.0",
        coverage: None,
        probe: (60.17, 24.94),
    },
    Aerial {
        country: "US",
        address: Address::Tiles(
            "https://apps.geo.fpac.usda.gov/geo-imagery/rest/services/naip/conus_naip/ImageServer/exportImage?f=image&format=jpg&bbox={bbox}&bboxSR=3857&imageSR=3857&size={width},{height}",
        ),
        max_zoom: 18,
        credit: "Imagery: USDA National Agriculture Imagery Program",
        coverage: Some([-125.0, 24.0, -66.5, 49.6]),
        probe: (37.745, -119.59),
    },
    Aerial {
        country: "US",
        address: Address::Tiles(
            "https://imagery.geoplatform.gov/iipp/rest/services/NAIP/NAIP2021_Hawaii/ImageServer/exportImage?f=image&format=jpg&bbox={bbox}&bboxSR=3857&imageSR=3857&size={width},{height}",
        ),
        max_zoom: 18,
        credit: "Imagery: USDA National Agriculture Imagery Program",
        coverage: Some([-160.6, 18.8, -154.7, 22.4]),
        probe: (21.262, -157.806),
    },
    Aerial {
        country: "US",
        address: Address::Tiles(
            "https://basemap.nationalmap.gov/arcgis/rest/services/USGSImageryOnly/MapServer/tile/{z}/{y}/{x}",
        ),
        max_zoom: 16,
        credit: "Map services and data available from U.S. Geological Survey, National Geospatial Program",
        coverage: None,
        probe: (61.22, -149.89),
    },
    Aerial {
        country: "CA",
        address: Address::Wms {
            server: "https://ws.geoservices.lrc.gov.on.ca/arcgis5/services/AerialImagery/GEO_Imagery_Data_Service_2023to2027/ImageServer/WMSServer/",
            layers: "GEO_Imagery_Data_Service_2023to2027:None",
            style: "",
        },
        max_zoom: 19,
        credit: "Contains information licensed under the Open Government Licence – Ontario",
        coverage: Some([-83.5, 41.6, -74.3, 47.0]),
        probe: (43.65, -79.38),
    },
    Aerial {
        country: "CA",
        address: Address::Wms {
            server: "https://ws.geoservices.lrc.gov.on.ca/arcgis5/services/AerialImagery/GEO_Imagery_Data_Service_2018to2022/ImageServer/WMSServer/",
            layers: "GEO_Imagery_Data_Service_2018to2022:None",
            style: "",
        },
        max_zoom: 19,
        credit: "Contains information licensed under the Open Government Licence – Ontario",
        coverage: Some([-95.2, 41.6, -74.3, 51.5]),
        probe: (45.58, -78.36),
    },
    Aerial {
        country: "JP",
        address: Address::Tiles(
            "https://cyberjapandata.gsi.go.jp/xyz/seamlessphoto/{z}/{x}/{y}.jpg",
        ),
        max_zoom: 18,
        credit: "GSI Tiles, Geospatial Information Authority of Japan, maps.gsi.go.jp/development/ichiran.html",
        coverage: None,
        probe: (35.36, 138.73),
    },
    Aerial {
        country: "AR",
        address: Address::Tiles(
            "https://imagenes.ign.gob.ar/geoserver/gwc/service/tms/1.0.0/mosaicos_vuelos@EPSG%3A3857@png/{z}/{x}/{-y}.png",
        ),
        max_zoom: 19,
        credit: "Ortofotos: Instituto Geográfico Nacional de la República Argentina",
        coverage: None,
        probe: (-34.6, -58.38),
    },
];

#[cfg(test)]
mod tests {
    use super::{SATELLITE_CREDIT, aerial, aerial_near};
    use crate::projection::Projection;
    use crate::texts::Texts;
    use crate::view::View;
    use crate::{FrameSize, Language};

    #[test]
    fn only_the_photos_that_reach_the_frame_are_asked_for() {
        // Around a place, the sources of its country that cover it.
        let near = |country: &str, latitude: f64, longitude: f64| -> Vec<String> {
            let projection = Projection::of_track(&[latitude]);
            let view = View::of_route(
                &[projection.point(latitude, longitude)],
                projection,
                FrameSize {
                    width: 1920,
                    height: 1080,
                },
            );
            aerial(country)
                .into_iter()
                .filter(|source| source.reaches(&view))
                .map(|source| source.credit)
                .collect()
        };
        let bolzano =
            "Ortofoto 2023: © Provincia Autonoma di Bolzano – Alto Adige, CC BY 4.0, edited";
        assert_eq!(near("IT", 46.9, 11.4), [bolzano]);
        assert!(near("IT", 41.9, 12.5).is_empty());
        assert_eq!(near("LI", 47.14, 9.52), ["Orthofoto: © swisstopo, edited"]);
        assert!(near("NO", 60.0, 10.0).is_empty());
        let saarland = near("DE", 49.23, 7.0);
        assert!(saarland.iter().any(|credit| credit.contains("LVGL-SL")));
        let slovakia = "Ortofotomozaika SR © GKÚ Bratislava, NLC, CC BY 4.0, edited";
        assert_eq!(near("SK", 49.16, 20.13), [slovakia]);
    }

    #[test]
    fn the_photos_beyond_a_border_are_those_of_the_countries_there() {
        let beyond = |country: &str, place: (f64, f64)| -> Vec<String> {
            let photos = aerial_near(&[place], &aerial(country));
            photos.into_iter().map(|source| source.credit).collect()
        };
        let has = |credits: &[String], owner: &str| {
            assert_eq!(credits.len(), 1, "{credits:?}");
            assert!(credits[0].contains(owner), "{credits:?}");
        };
        // Morskie Oko and the lake Štrbské pleso.
        has(&beyond("SK", (49.197, 20.07)), "geoportal.gov.pl");
        has(&beyond("PL", (49.121, 20.06)), "GKÚ");
        // The summit of Rysy, 2 km inside Slovakia on the borders the
        // program has.
        has(&beyond("SK", (49.1795, 20.0881)), "geoportal.gov.pl");
        // Liechtenstein is on the photos of Switzerland.
        has(&beyond("AT", (47.14, 9.52)), "swisstopo");
        has(&beyond("CH", (47.14, 9.52)), "basemap.at");
        // Warsaw, and a country without photos.
        assert!(beyond("PL", (52.23, 21.01)).is_empty());
        assert!(beyond("PL", (53.9, 27.56)).is_empty());
    }

    #[test]
    fn a_credit_has_the_year_when_the_owner_asks_for_it() {
        let year = jiff::ZonedDateTime::now().year();
        assert_eq!(
            aerial("CZ")[0].credit,
            format!("Ortofoto: ČÚZK, {year}, CC BY 4.0, edited")
        );
    }

    #[test]
    fn the_credit_of_the_satellite_images_is_all_in_polish() {
        assert_eq!(
            Texts::of(Language::Polish).credit(SATELLITE_CREDIT),
            "Zdjęcia: EOxCloudless, cloudless.eox.at, EOX, CC BY 4.0 (zmodyfikowane dane Copernicus Sentinel 2016), przerobione"
        );
    }
}
