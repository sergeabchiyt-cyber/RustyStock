//! The nine markets on the dashboard and the directory of US companies.

use crate::i18n::{Msg, m};
use std::sync::LazyLock;

pub struct Group {
    pub name: Option<Msg>,
    pub symbols: Vec<&'static str>,
}

pub struct MarketInfo {
    pub id: &'static str,
    pub name: Msg,
    pub indexes: &'static [(&'static str, &'static str)],
    /// What to search for top stories.
    pub news: &'static str,
    /// The daily move, in percent, that gets the strongest heatmap colour.
    pub full_scale: f64,
    pub always_open: bool,
    pub groups: Vec<Group>,
}

impl MarketInfo {
    pub fn symbols(&self) -> Vec<String> {
        self.groups.iter().flat_map(|g| g.symbols.iter().map(ToString::to_string)).collect()
    }
}

fn sectors(text: &'static str) -> Vec<Group> {
    text.lines()
        .filter_map(|line| line.trim().split_once(':'))
        .map(|(sector, symbols)| Group {
            name: Some(match sector {
                "tech" => m::SECTOR_TECH,
                "media" => m::SECTOR_MEDIA,
                "consumer" => m::SECTOR_CONSUMER,
                "finance" => m::SECTOR_FINANCE,
                "health" => m::SECTOR_HEALTH,
                "industry" => m::SECTOR_INDUSTRY,
                "energy" => m::SECTOR_ENERGY,
                "materials" => m::SECTOR_MATERIALS,
                "utilities" => m::SECTOR_UTILITIES,
                other => unreachable!("unknown sector {other}"),
            }),
            symbols: symbols.split_whitespace().collect(),
        })
        .collect()
}

fn one_group(symbols: &'static str) -> Vec<Group> {
    vec![Group { name: None, symbols: symbols.split_whitespace().collect() }]
}

pub static MARKETS: LazyLock<Vec<MarketInfo>> = LazyLock::new(|| {
    vec![
        MarketInfo {
            id: "us",
            name: m::MARKET_US,
            indexes: &[
                ("^GSPC", "S&P 500"),
                ("^IXIC", "Nasdaq Composite"),
                ("^DJI", "Dow Jones"),
                ("^RUT", "Russell 2000"),
            ],
            news: "S&P 500",
            full_scale: 3.0,
            always_open: false,
            groups: sectors(
                "tech: AAPL MSFT NVDA AVGO ORCL CRM AMD CSCO ADBE IBM QCOM INTU TXN NOW AMAT MU INTC PLTR
                 media: GOOGL META NFLX DIS TMUS VZ T CMCSA
                 consumer: AMZN TSLA WMT COST HD PG KO PEP MCD NKE PM SBUX LOW
                 finance: BRK-B JPM V MA BAC WFC GS MS AXP BLK C SCHW
                 health: LLY UNH JNJ ABBV MRK TMO ABT PFE AMGN ISRG DHR
                 industry: GE CAT RTX HON UNP BA UBER DE LMT UPS
                 energy: XOM CVX COP SLB
                 materials: LIN SHW FCX
                 utilities: NEE SO DUK",
            ),
        },
        MarketInfo {
            id: "india",
            name: m::MARKET_INDIA,
            indexes: &[
                ("^NSEI", "Nifty 50"),
                ("^BSESN", "Sensex"),
                ("^NSEBANK", "Nifty Bank"),
            ],
            news: "Nifty 50",
            full_scale: 3.0,
            always_open: false,
            groups: sectors(
                "finance: HDFCBANK.NS ICICIBANK.NS SBIN.NS BAJFINANCE.NS KOTAKBANK.NS AXISBANK.NS LICI.NS
                 tech: TCS.NS INFY.NS HCLTECH.NS WIPRO.NS TECHM.NS
                 energy: RELIANCE.NS ONGC.NS COALINDIA.NS
                 consumer: HINDUNILVR.NS ITC.NS MARUTI.NS M&M.NS TITAN.NS ASIANPAINT.NS NESTLEIND.NS
                 industry: LT.NS ADANIPORTS.NS BEL.NS
                 media: BHARTIARTL.NS
                 materials: ULTRACEMCO.NS TATASTEEL.NS JSWSTEEL.NS
                 health: SUNPHARMA.NS DRREDDY.NS
                 utilities: NTPC.NS POWERGRID.NS",
            ),
        },
        MarketInfo {
            id: "germany",
            name: m::MARKET_GERMANY,
            indexes: &[
                ("^GDAXI", "DAX"),
                ("^MDAXI", "MDAX"),
                ("^STOXX50E", "Euro Stoxx 50"),
            ],
            news: "DAX index",
            full_scale: 3.0,
            always_open: false,
            groups: sectors(
                "tech: SAP.DE IFX.DE
                 industry: SIE.DE AIR.DE ENR.DE RHM.DE MTX.DE DHL.DE DTG.DE
                 finance: ALV.DE MUV2.DE DBK.DE CBK.DE HNR1.DE DB1.DE
                 consumer: BMW.DE MBG.DE VOW3.DE P911.DE ADS.DE HEN3.DE BEI.DE CON.DE
                 health: MRK.DE BAYN.DE SHL.DE FRE.DE FME.DE
                 media: DTE.DE
                 materials: BAS.DE HEI.DE
                 utilities: EOAN.DE RWE.DE",
            ),
        },
        MarketInfo {
            id: "canada",
            name: m::MARKET_CANADA,
            indexes: &[
                ("^GSPTSE", "S&P/TSX Composite"),
                ("TX60.TS", "S&P/TSX 60"),
                ("CAD=X", "USD/CAD"),
            ],
            news: "TSX composite",
            full_scale: 3.0,
            always_open: false,
            groups: sectors(
                "finance: RY.TO TD.TO BMO.TO BNS.TO CM.TO MFC.TO SLF.TO BN.TO NA.TO
                 tech: SHOP.TO CSU.TO GIB-A.TO
                 energy: ENB.TO CNQ.TO SU.TO TRP.TO CVE.TO IMO.TO
                 industry: CP.TO CNR.TO WCN.TO TRI.TO
                 materials: AEM.TO ABX.TO NTR.TO WPM.TO FNV.TO
                 consumer: ATD.TO DOL.TO L.TO
                 media: BCE.TO T.TO RCI-B.TO
                 utilities: FTS.TO H.TO",
            ),
        },
        MarketInfo {
            id: "australia",
            name: m::MARKET_AUSTRALIA,
            indexes: &[
                ("^AXJO", "S&P/ASX 200"),
                ("^AORD", "All Ordinaries"),
                ("AUDUSD=X", "AUD/USD"),
            ],
            news: "ASX 200",
            full_scale: 3.0,
            always_open: false,
            groups: sectors(
                "finance: CBA.AX NAB.AX WBC.AX ANZ.AX MQG.AX QBE.AX SUN.AX
                 materials: BHP.AX RIO.AX FMG.AX NST.AX S32.AX AMC.AX
                 health: CSL.AX RMD.AX COH.AX SHL.AX
                 consumer: WES.AX WOW.AX COL.AX ALL.AX
                 industry: GMG.AX TCL.AX BXB.AX QAN.AX
                 energy: WDS.AX STO.AX
                 tech: XRO.AX WTC.AX
                 media: TLS.AX REA.AX
                 utilities: ORG.AX",
            ),
        },
        MarketInfo {
            id: "saudi",
            name: m::MARKET_SAUDI,
            indexes: &[
                ("^TASI.SR", "Tadawul All Share"),
                ("BZ=F", "Brent"),
                ("SAR=X", "USD/SAR"),
            ],
            news: "Saudi Aramco",
            full_scale: 3.0,
            always_open: false,
            groups: sectors(
                "energy: 2222.SR 2380.SR
                 finance: 1120.SR 1180.SR 1010.SR 1150.SR 1060.SR 1050.SR 1080.SR 8210.SR
                 materials: 2010.SR 1211.SR 2020.SR 2290.SR
                 media: 7010.SR 7020.SR 7030.SR
                 utilities: 2082.SR 5110.SR
                 consumer: 2280.SR 4190.SR 2050.SR
                 health: 4013.SR 4002.SR
                 tech: 7203.SR 7202.SR",
            ),
        },
        MarketInfo {
            id: "poland",
            name: m::MARKET_POLAND,
            indexes: &[
                ("WIG20.WA", "WIG20"),
                ("WIG.WA", "WIG"),
                ("MWIG40.WA", "mWIG40"),
                ("PLN=X", "USD/PLN"),
            ],
            news: "Poland WIG20",
            full_scale: 3.0,
            always_open: false,
            groups: sectors(
                "finance: PKO.WA PEO.WA EBP.WA PZU.WA ING.WA MBK.WA ALR.WA KRU.WA
                 energy: PKN.WA
                 materials: KGH.WA
                 consumer: LPP.WA DNP.WA ALE.WA ZAB.WA MDV.WA PCO.WA
                 tech: ACP.WA CDR.WA
                 media: OPL.WA CPS.WA
                 utilities: PGE.WA TPE.WA ENA.WA
                 industry: BDX.WA",
            ),
        },
        MarketInfo {
            id: "crypto",
            name: m::MARKET_CRYPTO,
            indexes: &[
                ("BTC-USD", "Bitcoin"),
                ("ETH-USD", "Ethereum"),
                ("SOL-USD", "Solana"),
                ("XRP-USD", "XRP"),
            ],
            news: "Bitcoin",
            full_scale: 6.0,
            always_open: true,
            groups: one_group(
                "BTC-USD ETH-USD XRP-USD BNB-USD SOL-USD DOGE-USD ADA-USD TRX-USD AVAX-USD LINK-USD
                 XLM-USD BCH-USD LTC-USD DOT-USD HBAR-USD SHIB-USD XMR-USD ETC-USD AAVE-USD ATOM-USD",
            ),
        },
        MarketInfo {
            id: "forex",
            name: m::MARKET_FOREX,
            indexes: &[
                ("DX-Y.NYB", "US Dollar Index"),
                ("EURUSD=X", "EUR/USD"),
                ("USDJPY=X", "USD/JPY"),
                ("GBPUSD=X", "GBP/USD"),
            ],
            news: "forex dollar",
            full_scale: 1.0,
            always_open: false,
            groups: one_group(
                "EURUSD=X USDJPY=X GBPUSD=X AUDUSD=X USDCAD=X USDCHF=X NZDUSD=X EURGBP=X
                 EURJPY=X GBPJPY=X EURCHF=X USDCNY=X USDINR=X USDPLN=X USDMXN=X USDTRY=X
                 USDSEK=X USDZAR=X",
            ),
        },
    ]
});

pub fn market(id: &str) -> Option<&'static MarketInfo> {
    MARKETS.iter().find(|market| market.id == id)
}

pub struct Listed {
    pub symbol: &'static str,
    pub cik: u32,
    pub name: &'static str,
}

/// The largest companies that report to the SEC, from its public-domain ticker list.
/// Sorted by ticker.
pub static US_COMPANIES: LazyLock<Vec<Listed>> = LazyLock::new(|| {
    include_str!("../../data/us_companies.csv")
        .lines()
        .skip(1)
        .filter_map(|line| {
            let (symbol, rest) = line.split_once(',')?;
            let (cik, name) = rest.split_once(',')?;
            Some(Listed { symbol, cik: cik.parse().ok()?, name: name.trim_matches('"') })
        })
        .collect()
});

pub fn us_company(symbol: &str) -> Option<&'static Listed> {
    US_COMPANIES.iter().find(|company| company.symbol == symbol)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashSet;

    #[test]
    fn every_market_is_well_formed() {
        assert_eq!(MARKETS.len(), 9);
        for market in MARKETS.iter() {
            let symbols = market.symbols();
            let unique: HashSet<_> = symbols.iter().collect();
            assert_eq!(unique.len(), symbols.len(), "duplicate in {}", market.id);
            assert!(symbols.len() >= 18, "{}", market.id);
            for symbol in &symbols {
                assert_eq!(super::super::clean_symbol(symbol).as_ref(), Some(symbol));
            }
        }
    }

    #[test]
    fn the_directory_loads() {
        assert!(US_COMPANIES.len() > 800);
        let apple = us_company("AAPL").unwrap();
        assert_eq!((apple.cik, apple.name), (320_193, "Apple Inc."));
        assert!(US_COMPANIES.iter().all(|c| !c.name.contains('"')));
    }
}
