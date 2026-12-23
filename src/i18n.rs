//! Every piece of text, in every language. A missing translation doesn't compile.
//!
//! To add a language, add a variant to [`Lang`] and a column to the table in [`m`].

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Lang {
    #[default]
    En,
    Pl,
    Ar,
}

/// One message in every language, in the order of [`Lang::ALL`].
#[derive(Clone, Copy)]
pub struct Msg([&'static str; 3]);

impl Lang {
    pub const ALL: [Lang; 3] = [Lang::En, Lang::Pl, Lang::Ar];

    pub fn t(self, message: Msg) -> &'static str {
        message.0[self as usize]
    }

    pub fn code(self) -> &'static str {
        ["en", "pl", "ar"][self as usize]
    }

    /// The language's own name.
    pub fn name(self) -> &'static str {
        ["English", "Polski", "العربية"][self as usize]
    }

    pub fn english_name(self) -> &'static str {
        ["English", "Polish", "Arabic"][self as usize]
    }

    pub fn dir(self) -> &'static str {
        if self == Self::Ar { "rtl" } else { "ltr" }
    }

    pub fn comma(self) -> &'static str {
        if self == Self::Ar { "، " } else { ", " }
    }

    pub fn parse(code: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|lang| lang.code() == code)
    }

    /// The first supported language in the header. Browsers list them by preference.
    pub fn from_accept_language(header: &str) -> Self {
        header
            .split(',')
            .filter_map(|entry| entry.trim().split(['-', ';']).next())
            .find_map(|code| Self::parse(&code.to_ascii_lowercase()))
            .unwrap_or_default()
    }
}

macro_rules! messages {
    ($($name:ident: $en:literal, $pl:literal, $ar:literal;)*) => {
        $(pub const $name: Msg = Msg([$en, $pl, $ar]);)*
        #[cfg(test)]
        pub const EVERY: &[(&str, Msg)] = &[$((stringify!($name), $name)),*];
    };
}

#[rustfmt::skip]
pub mod m {
    use super::Msg;

    messages! {
        // Navigation and general
        MARKETS: "Markets", "Rynki", "الأسواق";
        COMPANIES: "Companies", "Spółki", "الشركات";
        WATCHLIST: "Watchlist", "Obserwowane", "قائمة المتابعة";
        ALERTS: "Alerts", "Alerty", "التنبيهات";
        ACCOUNT: "Account", "Konto", "الحساب";
        MENU: "Menu", "Menu", "القائمة";
        MAIN_MENU: "Main menu", "Menu główne", "القائمة الرئيسية";
        SKIP: "Skip to content", "Przejdź do treści", "انتقل إلى المحتوى";
        OPEN_STOCKS: "Open stocks", "Otwarte spółki", "الأسهم المفتوحة";
        LANGUAGE: "Language", "Język", "اللغة";
        THEME: "Theme", "Motyw", "المظهر";
        THEME_AUTO: "Auto", "Auto", "تلقائي";
        THEME_LIGHT: "Light", "Jasny", "فاتح";
        THEME_DARK: "Dark", "Ciemny", "داكن";
        SEARCH: "Search", "Szukaj", "بحث";
        SEARCH_PROMPT: "Search by name or ticker", "Szukaj po nazwie lub symbolu", "ابحث بالاسم أو الرمز";
        SEARCH_HINT: "Stocks, funds, indexes, crypto and currencies from exchanges around the world.", "Akcje, fundusze, indeksy, kryptowaluty i waluty z giełd na całym świecie.", "أسهم وصناديق ومؤشرات وعملات رقمية وعملات من بورصات حول العالم.";
        SEARCH_FAILED: "Search isn't answering. Try again in a moment.", "Wyszukiwarka nie odpowiada. Spróbuj za chwilę.", "البحث لا يستجيب الآن. حاول بعد لحظات.";
        NO_RESULTS: "Nothing found. Try the ticker, or part of the name.", "Brak wyników. Wpisz symbol lub część nazwy.", "لا توجد نتائج. جرّب الرمز أو جزءًا من الاسم.";
        CLOSE: "Close", "Zamknij", "إغلاق";
        SAVE: "Save", "Zapisz", "حفظ";
        ADD: "Add", "Dodaj", "إضافة";
        CREATE: "Create", "Utwórz", "إنشاء";
        REMOVE: "Remove", "Usuń", "إزالة";
        GO_BACK: "Go back", "Wróć", "رجوع";
        GO_MARKETS: "Go to markets", "Przejdź do rynków", "الذهاب إلى الأسواق";
        LOADING: "Loading…", "Wczytywanie…", "جارٍ التحميل…";
        REQUEST_FAILED: "That didn't work. Check your connection and try again.", "Nie udało się. Sprawdź połączenie i spróbuj ponownie.", "لم ينجح ذلك. تحقق من الاتصال وحاول مجددًا.";
        DISCLAIMER: "RustyStock isn't a broker, and nothing here is financial advice. Prices can be delayed or wrong.", "RustyStock nie jest domem maklerskim, a treści nie są poradą inwestycyjną. Ceny mogą być opóźnione lub błędne.", "RustyStock ليس وسيطًا ماليًا، ولا شيء هنا يُعد نصيحة مالية. قد تكون الأسعار متأخرة أو غير دقيقة.";
        DATA_CREDIT: "Market data from Yahoo Finance.", "Dane rynkowe z Yahoo Finance.", "بيانات السوق من ياهو فاينانس.";
        API: "API", "API", "واجهة API";
        FREE_SOFTWARE: "Free software, without warranty.", "Wolne oprogramowanie, bez gwarancji.", "برنامج حر، دون أي ضمان.";
        SOURCE_CODE: "Source code", "Kod źródłowy", "الشيفرة المصدرية";

        // Landing page
        LANDING_TITLE: "The whole market on one page", "Cały rynek na jednej stronie", "السوق كله في صفحة واحدة";
        LANDING_TEXT: "Follow stocks, indexes, currencies and crypto across nine markets, with charts, company figures and price alerts. It's free, open source, and easy to run on your own server.", "Śledź akcje, indeksy, waluty i kryptowaluty na dziewięciu rynkach: wykresy, dane spółek i alerty cenowe. Za darmo, z otwartym kodem i łatwe do uruchomienia na własnym serwerze.", "تابع الأسهم والمؤشرات والعملات والعملات الرقمية في تسعة أسواق، مع الرسوم البيانية وأرقام الشركات وتنبيهات الأسعار. مجاني ومفتوح المصدر وسهل التشغيل على خادمك.";
        LOOK_AROUND: "Browse the markets", "Przeglądaj rynki", "تصفّح الأسواق";
        FEATURES_TITLE: "What's in it", "Co znajdziesz w środku", "ماذا ستجد";
        FEATURE_CHARTS: "Charts", "Wykresy", "الرسوم البيانية";
        FEATURE_CHARTS_TEXT: "Candles or a line, from one day to the full history. Twelve indicators, trend lines, price levels and Fibonacci.", "Świece lub linia, od jednego dnia po pełną historię. Dwanaście wskaźników, linie trendu, poziomy cen i Fibonacci.", "شموع أو خط، من يوم واحد إلى كامل التاريخ. اثنا عشر مؤشرًا وخطوط اتجاه ومستويات أسعار وفيبوناتشي.";
        FEATURE_FUNDAMENTALS: "Company figures", "Dane spółek", "أرقام الشركات";
        FEATURE_FUNDAMENTALS_TEXT: "Revenue, profit, margins, valuation, dividends and what analysts expect.", "Przychody, zysk, marże, wycena, dywidendy i oczekiwania analityków.", "الإيرادات والأرباح والهوامش والتقييم والتوزيعات وتوقعات المحللين.";
        FEATURE_LISTS: "Watchlists", "Listy obserwowanych", "قوائم المتابعة";
        FEATURE_LISTS_TEXT: "Star up to 50 symbols, and sort more into ten lists of your own.", "Oznacz gwiazdką do 50 symboli, a kolejne ułóż w dziesięciu własnych listach.", "ضع نجمة على 50 رمزًا، ورتّب المزيد في عشر قوائم خاصة بك.";
        FEATURE_ALERTS: "Price alerts", "Alerty cenowe", "تنبيهات الأسعار";
        FEATURE_ALERTS_TEXT: "Pick a price, or a moving average to cross. RustyStock checks every few minutes and tells you.", "Wybierz cenę albo średnią kroczącą do przecięcia. RustyStock sprawdza co kilka minut i daje znać.", "اختر سعرًا أو متوسطًا متحركًا يعبره السعر. يتحقق RustyStock كل بضع دقائق ويخبرك.";
        FEATURE_DIGEST: "A weekly email", "Cotygodniowy e-mail", "رسالة أسبوعية";
        FEATURE_DIGEST_TEXT: "On Mondays, how your lists moved and what was in the news. Only if you ask for it.", "W poniedziałki: jak zmieniły się Twoje listy i co było w wiadomościach. Tylko na życzenie.", "كل اثنين: كيف تحركت قوائمك وماذا ورد في الأخبار. فقط إذا طلبتها.";
        FEATURE_OWN: "Yours to run", "Na Twoim serwerze", "على خادمك";
        FEATURE_OWN_TEXT: "One program and one database file. It works without signing up with any data provider.", "Jeden program i jeden plik bazy danych. Działa bez kont u dostawców danych.", "برنامج واحد وملف قاعدة بيانات واحد. يعمل من دون التسجيل لدى أي مزود بيانات.";

        // Markets
        MARKET_US: "United States", "Stany Zjednoczone", "الولايات المتحدة";
        MARKET_INDIA: "India", "Indie", "الهند";
        MARKET_GERMANY: "Germany", "Niemcy", "ألمانيا";
        MARKET_CANADA: "Canada", "Kanada", "كندا";
        MARKET_AUSTRALIA: "Australia", "Australia", "أستراليا";
        MARKET_SAUDI: "Saudi Arabia", "Arabia Saudyjska", "السعودية";
        MARKET_POLAND: "Poland", "Polska", "بولندا";
        MARKET_CRYPTO: "Crypto", "Kryptowaluty", "العملات الرقمية";
        MARKET_FOREX: "Currencies", "Waluty", "العملات";
        SECTOR_TECH: "Technology", "Technologia", "التكنولوجيا";
        SECTOR_MEDIA: "Media and telecom", "Media i telekomunikacja", "الإعلام والاتصالات";
        SECTOR_CONSUMER: "Consumer", "Dobra konsumpcyjne", "السلع الاستهلاكية";
        SECTOR_FINANCE: "Finance", "Finanse", "المال";
        SECTOR_HEALTH: "Health care", "Ochrona zdrowia", "الرعاية الصحية";
        SECTOR_INDUSTRY: "Industry", "Przemysł", "الصناعة";
        SECTOR_ENERGY: "Energy", "Energia", "الطاقة";
        SECTOR_MATERIALS: "Materials", "Surowce", "المواد";
        SECTOR_UTILITIES: "Utilities", "Usługi komunalne", "المرافق";
        OPEN_ALWAYS: "Open around the clock", "Otwarte całą dobę", "مفتوح على مدار الساعة";
        OPEN_UNTIL: "Open until {time}, {city} time", "Otwarte do {time}, czas: {city}", "مفتوح حتى {time} بتوقيت {city}";
        OPENS_AT: "Closed. Opens at {time}, {city} time", "Zamknięte. Otwarcie o {time}, czas: {city}", "مغلق. يفتح عند {time} بتوقيت {city}";
        CLOSED_SINCE: "Closed since {time}, {city} time", "Zamknięte od {time}, czas: {city}", "مغلق منذ {time} بتوقيت {city}";
        HEATMAP_LABEL: "Heatmap of today's moves: {}", "Mapa dzisiejszych zmian: {}", "خريطة حركة اليوم: {}";
        HEATMAP_NOTE: "Tile size follows market value. Colour shows today's change.", "Wielkość pola zależy od kapitalizacji, a kolor od dzisiejszej zmiany.", "حجم المربع يتبع القيمة السوقية، واللون يبيّن تغيّر اليوم.";
        QUOTES: "Quotes", "Notowania", "الأسعار";
        MOVERS: "Biggest moves", "Największe zmiany", "أكبر التحركات";
        GAINERS: "Up the most", "Największe wzrosty", "الأكثر ارتفاعًا";
        LOSERS: "Down the most", "Największe spadki", "الأكثر انخفاضًا";
        NOBODY: "None today", "Dziś brak", "لا أحد اليوم";
        NEWS: "News", "Wiadomości", "الأخبار";
        NAME: "Name", "Nazwa", "الاسم";
        PRICE: "Price", "Cena", "السعر";
        DAY: "Today", "Dzisiaj", "اليوم";
        MINUTES_AGO: "{} min ago", "{} min temu", "قبل {} دقيقة";
        HOURS_AGO: "{} h ago", "{} godz. temu", "قبل {} ساعة";
        MONTHS: "Jan Feb Mar Apr May Jun Jul Aug Sep Oct Nov Dec", "sty lut mar kwi maj cze lip sie wrz paź lis gru", "يناير فبراير مارس أبريل مايو يونيو يوليو أغسطس سبتمبر أكتوبر نوفمبر ديسمبر";
        UNIT_TRILLION: "T", " bln", " تريليون";
        UNIT_BILLION: "B", " mld", " مليار";
        UNIT_MILLION: "M", " mln", " مليون";

        // Companies
        COMPANIES_TEXT: "{} of the largest companies that report to the US Securities and Exchange Commission. For anything else, use the search.", "{} największych spółek raportujących do amerykańskiej komisji SEC. Pozostałe znajdziesz w wyszukiwarce.", "{} من أكبر الشركات التي تقدم تقاريرها إلى هيئة الأوراق المالية الأمريكية. استخدم البحث لغيرها.";
        ELSEWHERE: "Funds and other exchanges", "Fundusze i inne giełdy", "الصناديق والبورصات الأخرى";
        FILTER: "Filter by name or ticker", "Filtruj po nazwie lub symbolu", "صفِّ بالاسم أو الرمز";
        BY_LETTER: "By letter", "Według liter", "حسب الحرف";

        // Stock pages
        AS_OF: "{time}, {city} time", "{time}, czas: {city}", "{time} بتوقيت {city}";
        DELAYED: "Can be {} minutes late", "Opóźnienie do {} minut", "قد يتأخر {} دقيقة";
        CHART: "Price chart", "Wykres ceny", "الرسم البياني للسعر";
        CHART_STYLE: "Chart style", "Rodzaj wykresu", "نوع الرسم";
        CANDLES: "Candles", "Świece", "شموع";
        LINE: "Line", "Linia", "خط";
        INDICATORS: "Indicators", "Wskaźniki", "المؤشرات الفنية";
        DRAW: "Draw", "Rysuj", "رسم";
        DRAW_TREND: "Trend line", "Linia trendu", "خط اتجاه";
        DRAW_LEVEL: "Price level", "Poziom ceny", "مستوى سعر";
        DRAW_FIB: "Fibonacci", "Fibonacci", "فيبوناتشي";
        DRAW_BOX: "Rectangle", "Prostokąt", "مستطيل";
        DRAW_CLEAR: "Remove all drawings", "Usuń wszystkie rysunki", "إزالة كل الرسومات";
        DRAW_HINT: "Pick a shape, then drag on the chart. Click a drawing to select it.", "Wybierz kształt i przeciągnij po wykresie. Kliknij rysunek, aby go zaznaczyć.", "اختر شكلًا ثم اسحب على الرسم. انقر على رسم لتحديده.";
        DRAW_REMOVE: "Remove this drawing", "Usuń ten rysunek", "إزالة هذا الرسم";
        FULLSCREEN: "Full screen", "Pełny ekran", "ملء الشاشة";
        RANGE: "Range", "Zakres", "المدة";
        RANGE_1D: "1D", "1D", "يوم";
        RANGE_5D: "5D", "5D", "5 أيام";
        RANGE_1M: "1M", "1M", "شهر";
        RANGE_6M: "6M", "6M", "6 أشهر";
        RANGE_YTD: "YTD", "YTD", "هذا العام";
        RANGE_1Y: "1Y", "1R", "سنة";
        RANGE_5Y: "5Y", "5L", "5 سنوات";
        RANGE_MAX: "Max", "Maks.", "الكل";
        CHART_HELP: "Price chart of {}. Arrow keys move through time, plus and minus zoom.", "Wykres ceny: {}. Strzałki przesuwają wykres w czasie, plus i minus zmieniają powiększenie.", "رسم سعر {}. الأسهم للتنقل عبر الزمن، وزائد وناقص للتكبير والتصغير.";
        CHART_FAILED: "The chart didn't load. Try another range, or reload the page.", "Nie udało się wczytać wykresu. Zmień zakres lub odśwież stronę.", "لم يُحمَّل الرسم. جرّب مدة أخرى أو أعد تحميل الصفحة.";
        CHART_EMPTY: "There are no prices for this range.", "Brak cen w tym zakresie.", "لا توجد أسعار لهذه المدة.";
        CHART_NEEDS_JS: "The chart needs JavaScript. Everything else on this page works without it.", "Wykres wymaga JavaScriptu. Reszta strony działa bez niego.", "يحتاج الرسم إلى جافاسكربت. بقية الصفحة تعمل من دونه.";
        KEY_FIGURES: "Key figures", "Najważniejsze dane", "أبرز الأرقام";
        DAY_RANGE: "Today's range", "Zakres dzienny", "نطاق اليوم";
        YEAR_RANGE: "52-week range", "Zakres 52 tygodni", "نطاق 52 أسبوعًا";
        MARKET_CAP: "Market value", "Kapitalizacja", "القيمة السوقية";
        VOLUME: "Volume", "Wolumen", "حجم التداول";
        AVERAGE_VOLUME: "Average volume", "Średni wolumen", "متوسط الحجم";
        PE: "Price to earnings", "Cena do zysku", "السعر إلى الربحية";
        FORWARD_PE: "Forward P/E", "Prognozowane C/Z", "السعر إلى الربحية المتوقعة";
        EPS: "Earnings per share", "Zysk na akcję", "ربحية السهم";
        DIVIDEND: "Dividend a year", "Roczna dywidenda", "التوزيعات السنوية";
        EX_DIVIDEND: "Ex-dividend date", "Dzień bez dywidendy", "تاريخ الاستحقاق";
        NEXT_EARNINGS: "Next earnings", "Następne wyniki", "النتائج القادمة";
        BETA: "Beta", "Beta", "بيتا";
        PRICE_TO_BOOK: "Price to book", "Cena do wartości księgowej", "السعر إلى القيمة الدفترية";
        GROSS_MARGIN: "Gross margin", "Marża brutto", "هامش الربح الإجمالي";
        OPERATING_MARGIN: "Operating margin", "Marża operacyjna", "هامش التشغيل";
        NET_MARGIN: "Net margin", "Marża netto", "هامش صافي الربح";
        RETURN_ON_EQUITY: "Return on equity", "Rentowność kapitału", "العائد على حقوق الملكية";
        FINANCIALS: "Financials", "Wyniki finansowe", "البيانات المالية";
        BY_YEAR: "Year", "Rok", "السنة";
        BY_QUARTER: "Quarter", "Kwartał", "الربع";
        REVENUE: "Revenue", "Przychody", "الإيرادات";
        NET_INCOME: "Net income", "Zysk netto", "صافي الربح";
        FREE_CASH_FLOW: "Free cash flow", "Wolne przepływy pieniężne", "التدفق النقدي الحر";
        CASH: "Cash", "Gotówka", "النقد";
        DEBT: "Debt", "Zadłużenie", "الديون";
        DEBT_TO_EQUITY: "Debt to equity", "Dług do kapitału", "الدين إلى حقوق الملكية";
        ABOUT: "About the company", "O spółce", "عن الشركة";
        SECTOR: "Sector", "Sektor", "القطاع";
        HEADQUARTERS: "Headquarters", "Siedziba", "المقر";
        EMPLOYEES: "Employees", "Zatrudnienie", "الموظفون";
        WEBSITE: "Website", "Strona internetowa", "الموقع";
        TECHNICALS: "Technicals", "Analiza techniczna", "التحليل الفني";
        TREND_STRONG_UP: "Strong uptrend", "Silny trend wzrostowy", "اتجاه صاعد قوي";
        TREND_UP: "Uptrend", "Trend wzrostowy", "اتجاه صاعد";
        TREND_MIXED: "No clear trend", "Brak wyraźnego trendu", "لا اتجاه واضح";
        TREND_DOWN: "Downtrend", "Trend spadkowy", "اتجاه هابط";
        TREND_STRONG_DOWN: "Strong downtrend", "Silny trend spadkowy", "اتجاه هابط قوي";
        TECHNICALS_COUNT: "Of the daily averages and oscillators, {up} point up, {flat} are neutral and {down} point down.", "Średnie i oscylatory dzienne: {up} w górę, {flat} neutralnie, {down} w dół.", "المتوسطات والمذبذبات اليومية: {up} للأعلى، {flat} محايدة، {down} للأسفل.";
        SHOW_READINGS: "Show the readings", "Pokaż odczyty", "عرض القراءات";
        LEAN_UP: "Up", "W górę", "للأعلى";
        LEAN_FLAT: "Neutral", "Neutralnie", "محايد";
        LEAN_DOWN: "Down", "W dół", "للأسفل";
        ANALYSTS: "Analysts", "Analitycy", "المحللون";
        ANALYST_COUNT: "{buy} say buy, {hold} say hold, {sell} say sell.", "Kupuj: {buy}, trzymaj: {hold}, sprzedaj: {sell}.", "شراء: {buy}، احتفاظ: {hold}، بيع: {sell}.";
        TARGET_LOW: "Lowest target", "Najniższa cena docelowa", "أدنى سعر مستهدف";
        TARGET_MEAN: "Average target", "Średnia cena docelowa", "متوسط السعر المستهدف";
        TARGET_HIGH: "Highest target", "Najwyższa cena docelowa", "أعلى سعر مستهدف";
        FILINGS: "SEC filings", "Raporty SEC", "إفصاحات SEC";
        NO_SYMBOL: "No such symbol", "Nie ma takiego symbolu", "لا يوجد رمز كهذا";
        NO_SYMBOL_TEXT: "Check the spelling. Shares outside the US need their exchange's ending, as in SAP.DE or 2222.SR.", "Sprawdź pisownię. Akcje spoza USA wymagają końcówki giełdy, np. PKN.WA lub SAP.DE.", "تحقق من الكتابة. الأسهم خارج الولايات المتحدة تحتاج إلى لاحقة البورصة، مثل 2222.SR أو SAP.DE.";

        // Lists
        STAR: "Add to watchlist", "Dodaj do obserwowanych", "أضف إلى قائمة المتابعة";
        UNSTAR: "Remove from watchlist", "Usuń z obserwowanych", "أزل من قائمة المتابعة";
        STARRED: "Starred", "Oznaczone gwiazdką", "المميزة بنجمة";
        YOUR_LISTS: "Your lists", "Twoje listy", "قوائمك";
        ADD_TO_LIST: "Add to list", "Dodaj do listy", "أضف إلى قائمة";
        LIST_COUNT: "{n} of {max}", "{n} z {max}", "{n} من {max}";
        SYMBOL: "Ticker", "Symbol", "الرمز";
        SYMBOL_EXAMPLE: "AAPL, SAP.DE, BTC-USD", "AAPL, PKN.WA, BTC-USD", "AAPL, 2222.SR, BTC-USD";
        LIST_EMPTY: "Nothing on this list yet", "Ta lista jest pusta", "لا شيء في هذه القائمة بعد";
        LIST_EMPTY_TEXT: "Type a ticker above, or press / to search by name and star what you find.", "Wpisz symbol powyżej albo naciśnij /, by wyszukać po nazwie i dodać gwiazdkę.", "اكتب رمزًا أعلاه، أو اضغط / للبحث بالاسم وضع نجمة على ما تجده.";
        NO_PRICE: "No price right now", "Chwilowo brak ceny", "لا سعر حاليًا";
        ALERT: "Alert", "Alert", "تنبيه";
        NEW_LIST: "New list", "Nowa lista", "قائمة جديدة";
        NEW_LIST_EXAMPLE: "Dividend payers", "Spółki dywidendowe", "أسهم التوزيعات";
        RENAME_LIST: "Rename this list", "Zmień nazwę listy", "إعادة تسمية القائمة";
        DELETE_LIST: "Delete this list", "Usuń tę listę", "حذف هذه القائمة";
        DELETE_SURE: "Delete this list and everything on it?", "Usunąć listę i całą jej zawartość?", "هل تريد حذف القائمة وكل ما فيها؟";

        // Alerts
        SET_ALERT: "Set an alert", "Ustaw alert", "ضبط تنبيه";
        NEW_ALERT: "New alert", "Nowy alert", "تنبيه جديد";
        ALERT_WHEN: "Tell me when the price", "Powiadom, gdy cena", "أخبرني عندما السعر";
        ALERT_ABOVE: "rises to", "wzrośnie do", "يرتفع إلى";
        ALERT_BELOW: "falls to", "spadnie do", "ينخفض إلى";
        ALERT_AVERAGE: "crosses its {}-day average", "przetnie średnią {}-dniową", "يعبر متوسط {} يومًا";
        TARGET: "Price", "Cena", "السعر";
        ALERT_BY_EMAIL: "It goes off once, by email and on your alerts page.", "Zadziała raz: e-mailem i na stronie alertów.", "يعمل مرة واحدة، بالبريد وفي صفحة التنبيهات.";
        ALERT_IN_APP: "It goes off once, on your alerts page. This server doesn't send email.", "Zadziała raz, na stronie alertów. Ten serwer nie wysyła e-maili.", "يعمل مرة واحدة في صفحة التنبيهات. هذا الخادم لا يرسل بريدًا.";
        ALERT_SIGNED_OUT: "Sign in to get told when the price gets where you want it.", "Zaloguj się, aby otrzymać powiadomienie o wybranej cenie.", "سجّل الدخول لتصلك رسالة عندما يبلغ السعر ما تريده.";
        ALERTS_EMPTY: "No alerts yet", "Brak alertów", "لا تنبيهات بعد";
        ALERTS_EMPTY_TEXT: "Set one here, or on any stock's page.", "Ustaw alert tutaj lub na stronie dowolnej spółki.", "اضبط تنبيهًا هنا أو من صفحة أي سهم.";
        ALERTS_ACTIVE: "Waiting", "Oczekujące", "قيد الانتظار";
        ALERTS_PAST: "Went off", "Zadziałały", "انطلقت";
        ALERT_HIT: "At {price}, {time} UTC", "Przy {price}, {time} UTC", "عند {price}، {time} UTC";
        COND_ABOVE: "Rises to {}", "Wzrośnie do {}", "يرتفع إلى {}";
        COND_BELOW: "Falls to {}", "Spadnie do {}", "ينخفض إلى {}";
        COND_AVERAGE: "Crosses its {}-day average", "Przetnie średnią {}-dniową", "يعبر متوسط {} يومًا";
        ALERT_NOT_SET: "The alert wasn't set", "Alert nie został ustawiony", "لم يُضبط التنبيه";
        ALERT_BAD_PRICE: "Enter a price above zero, using digits only.", "Podaj cenę większą od zera, używając samych cyfr.", "أدخل سعرًا أكبر من صفر بالأرقام فقط.";
        ALERT_BAD_KIND: "Pick one of the conditions on the form.", "Wybierz jeden z warunków z formularza.", "اختر أحد الشروط في النموذج.";
        ALERT_ALREADY_ABOVE: "The price is {}, which is already there. Pick a higher one, or choose \"falls to\".", "Cena wynosi {}, więc warunek jest już spełniony. Podaj wyższą cenę lub wybierz „spadnie do”.", "السعر الآن {}، أي أنه بلغ ذلك بالفعل. اختر سعرًا أعلى أو «ينخفض إلى».";
        ALERT_ALREADY_BELOW: "The price is {}, which is already there. Pick a lower one, or choose \"rises to\".", "Cena wynosi {}, więc warunek jest już spełniony. Podaj niższą cenę lub wybierz „wzrośnie do”.", "السعر الآن {}، أي أنه بلغ ذلك بالفعل. اختر سعرًا أدنى أو «يرتفع إلى».";
        ALERT_NO_HISTORY: "This one hasn't traded long enough to have that average.", "Ten walor jest notowany zbyt krótko, by policzyć tę średnią.", "لم يُتداول هذا الرمز مدة كافية لحساب هذا المتوسط.";

        // Accounts
        SIGN_IN: "Sign in", "Zaloguj się", "تسجيل الدخول";
        SIGN_UP: "Create an account", "Załóż konto", "إنشاء حساب";
        SIGN_OUT: "Sign out", "Wyloguj się", "تسجيل الخروج";
        EMAIL: "Email", "E-mail", "البريد الإلكتروني";
        YOUR_NAME: "Your name", "Imię", "اسمك";
        PASSWORD: "Password", "Hasło", "كلمة المرور";
        PASSWORD_HINT: "At least {} characters", "Co najmniej {} znaków", "{} أحرف على الأقل";
        PASSWORD_SHORT: "Use at least 8 characters for the password.", "Hasło musi mieć co najmniej 8 znaków.", "استخدم 8 أحرف على الأقل لكلمة المرور.";
        PASSWORD_LONG: "That password is too long. 200 characters is the limit.", "To hasło jest za długie. Limit to 200 znaków.", "كلمة المرور طويلة جدًا. الحد 200 حرف.";
        NAME_NEEDED: "Enter a name.", "Podaj nazwę.", "أدخل اسمًا.";
        EMAIL_INVALID: "That email address doesn't look right.", "Ten adres e-mail wygląda na błędny.", "عنوان البريد هذا لا يبدو صحيحًا.";
        EMAIL_TAKEN: "There is already an account with that email. Sign in instead.", "Konto z tym adresem już istnieje. Zaloguj się.", "يوجد حساب بهذا البريد. سجّل الدخول بدلًا من ذلك.";
        WRONG_SIGN_IN: "The email or password is wrong.", "Nieprawidłowy e-mail lub hasło.", "البريد أو كلمة المرور غير صحيحة.";
        WRONG_PASSWORD: "The current password is wrong.", "Obecne hasło jest nieprawidłowe.", "كلمة المرور الحالية غير صحيحة.";
        TOO_MANY: "Too many tries. Wait 15 minutes and try again.", "Zbyt wiele prób. Odczekaj 15 minut i spróbuj ponownie.", "محاولات كثيرة جدًا. انتظر 15 دقيقة ثم حاول مجددًا.";
        FORGOT: "Forgot your password?", "Nie pamiętasz hasła?", "نسيت كلمة المرور؟";
        NEW_HERE: "New here?", "Pierwszy raz tutaj?", "جديد هنا؟";
        HAVE_ACCOUNT: "Have an account?", "Masz już konto?", "لديك حساب؟";
        CONTINUE_WITH: "Continue with {}", "Kontynuuj przez {}", "المتابعة عبر {}";
        SIGNUPS_CLOSED: "This server isn't taking new accounts", "Ten serwer nie przyjmuje nowych kont", "هذا الخادم لا يقبل حسابات جديدة";
        SIGNUPS_CLOSED_TEXT: "Ask whoever runs it, or run your own copy of RustyStock.", "Zapytaj osobę, która go prowadzi, albo uruchom własną kopię RustyStock.", "اسأل من يديره، أو شغّل نسختك الخاصة من RustyStock.";
        RESET_TITLE: "Reset your password", "Zresetuj hasło", "إعادة تعيين كلمة المرور";
        RESET_INTRO: "Enter your email and we'll send you a link to choose a new one.", "Podaj e-mail, a wyślemy link do ustawienia nowego hasła.", "أدخل بريدك وسنرسل رابطًا لاختيار كلمة جديدة.";
        RESET_SEND: "Send the link", "Wyślij link", "إرسال الرابط";
        RESET_SENT: "If that address has an account, a link is on its way. It works for one hour.", "Jeśli ten adres ma konto, link jest w drodze. Działa przez godzinę.", "إذا كان لهذا العنوان حساب فالرابط في طريقه إليك. يعمل لمدة ساعة.";
        RESET_LOGGED: "This server doesn't send email. If that address has an account, the link is in the server's log: ask whoever runs it.", "Ten serwer nie wysyła e-maili. Jeśli ten adres ma konto, link jest w logu serwera: zapytaj administratora.", "هذا الخادم لا يرسل بريدًا. إذا كان لهذا العنوان حساب فالرابط في سجل الخادم: اسأل من يديره.";
        RESET_NEW: "Choose a new password", "Ustaw nowe hasło", "اختر كلمة مرور جديدة";
        RESET_EXPIRED: "This link has expired or was already used.", "Ten link wygasł lub został już użyty.", "انتهت صلاحية الرابط أو استُخدم من قبل.";
        RESET_AGAIN: "Get a new link", "Wyślij nowy link", "الحصول على رابط جديد";
        RESET_SUBJECT: "Reset your RustyStock password", "Zresetuj hasło do RustyStock", "إعادة تعيين كلمة مرور RustyStock";
        RESET_EMAIL: "Someone asked to reset the password for this address. The link works once, for one hour.", "Poproszono o reset hasła dla tego adresu. Link działa raz, przez godzinę.", "طلب أحدهم إعادة تعيين كلمة المرور لهذا العنوان. يعمل الرابط مرة واحدة خلال ساعة.";
        RESET_BUTTON: "Choose a new password", "Ustaw nowe hasło", "اختيار كلمة مرور جديدة";
        RESET_IGNORE: "If it wasn't you, ignore this email. Your password stays the same.", "Jeśli to nie Ty, zignoruj tę wiadomość. Hasło się nie zmieni.", "إن لم تكن أنت فتجاهل هذه الرسالة. لن تتغير كلمة مرورك.";
        CURRENT_PASSWORD: "Current password", "Obecne hasło", "كلمة المرور الحالية";
        NEW_PASSWORD: "New password", "Nowe hasło", "كلمة المرور الجديدة";
        CHANGE_PASSWORD: "Change password", "Zmień hasło", "تغيير كلمة المرور";
        DEVICES: "Other devices", "Inne urządzenia", "الأجهزة الأخرى";
        DEVICES_TEXT: "Signs you out everywhere except here.", "Wyloguje Cię wszędzie poza tym urządzeniem.", "يسجّل خروجك من كل مكان ما عدا هنا.";
        SIGN_OUT_OTHERS: "Sign out other devices", "Wyloguj inne urządzenia", "تسجيل الخروج من الأجهزة الأخرى";
        DELETE_ACCOUNT: "Delete account", "Usuń konto", "حذف الحساب";
        DELETE_ACCOUNT_TEXT: "This removes your account, lists and alerts for good.", "Konto, listy i alerty zostaną trwale usunięte.", "يحذف هذا حسابك وقوائمك وتنبيهاتك نهائيًا.";
        DELETE_CONFIRM: "Type {} to confirm", "Wpisz {}, aby potwierdzić", "اكتب {} للتأكيد";
        DELETE_MISMATCH: "That isn't this account's email, so nothing was deleted.", "To nie jest e-mail tego konta, więc nic nie usunięto.", "هذا ليس بريد هذا الحساب، لذلك لم يُحذف شيء.";
        DIGEST_OPT_IN: "Send me the weekly email", "Wysyłaj mi cotygodniowy e-mail", "أرسلوا لي الرسالة الأسبوعية";
        DIGEST_ABOUT: "Every Monday, how your lists moved over the last five sessions and the main headlines.", "W każdy poniedziałek: zmiany Twoich list z ostatnich pięciu sesji i główne wiadomości.", "كل اثنين: كيف تحركت قوائمك في آخر خمس جلسات وأبرز العناوين.";
        DIGEST_AI: "The tickers on your lists are sent to a language model to write the summary.", "Symbole z Twoich list trafiają do modelu językowego, który pisze podsumowanie.", "تُرسل رموز قوائمك إلى نموذج لغوي ليكتب الملخص.";
        NEEDS_SMTP: "This server isn't set up to send email yet.", "Ten serwer nie ma jeszcze skonfigurowanej poczty.", "لم يُضبط هذا الخادم لإرسال البريد بعد.";
        UNSUBSCRIBE: "Unsubscribe", "Wypisz się", "إلغاء الاشتراك";
        UNSUBSCRIBE_TEXT: "This stops the weekly email. Your alerts keep working.", "Cotygodniowy e-mail przestanie przychodzić. Alerty działają dalej.", "يوقف هذا الرسالة الأسبوعية. تبقى تنبيهاتك تعمل.";
        UNSUBSCRIBED: "Done. You won't get the weekly email any more.", "Gotowe. Nie wyślemy już cotygodniowego e-maila.", "تم. لن تصلك الرسالة الأسبوعية بعد الآن.";

        // Messages after an action
        FLASH_SAVED: "Saved.", "Zapisano.", "تم الحفظ.";
        FLASH_ADDED: "Added.", "Dodano.", "تمت الإضافة.";
        FLASH_REMOVED: "Removed.", "Usunięto.", "تمت الإزالة.";
        FLASH_ALERT: "The alert is set.", "Alert został ustawiony.", "تم ضبط التنبيه.";
        FLASH_PASSWORD: "Your password is changed, and other devices are signed out.", "Hasło zmienione, inne urządzenia wylogowane.", "تغيّرت كلمة مرورك وسُجّل الخروج من الأجهزة الأخرى.";
        FLASH_SESSIONS: "Other devices are signed out.", "Inne urządzenia zostały wylogowane.", "سُجّل الخروج من الأجهزة الأخرى.";
        FLASH_DELETED: "Your account is deleted.", "Konto zostało usunięte.", "حُذف حسابك.";
        FLASH_FULL: "That list is full. Remove something first.", "Ta lista jest pełna. Najpierw coś usuń.", "هذه القائمة ممتلئة. أزل شيئًا أولًا.";
        FLASH_LISTS_FULL: "You have ten lists, which is the most there can be.", "Masz już dziesięć list, czyli maksimum.", "لديك عشر قوائم، وهو الحد الأقصى.";
        FLASH_ALERTS_FULL: "You have 50 alerts waiting, which is the most there can be.", "Masz już 50 oczekujących alertów, czyli maksimum.", "لديك 50 تنبيهًا قيد الانتظار، وهو الحد الأقصى.";
        FLASH_SAME_NAME: "You already have a list with that name.", "Masz już listę o tej nazwie.", "لديك قائمة بهذا الاسم.";
        FLASH_NO_NAME: "Give the list a name.", "Nadaj liście nazwę.", "أعطِ القائمة اسمًا.";
        FLASH_UNKNOWN: "That ticker wasn't found. Try searching by name.", "Nie znaleziono symbolu. Spróbuj wyszukać po nazwie.", "لم يُعثر على هذا الرمز. جرّب البحث بالاسم.";
        FLASH_MISSING: "That list is gone.", "Tej listy już nie ma.", "هذه القائمة لم تعد موجودة.";
        FLASH_OAUTH: "The sign-in wasn't completed. Try again.", "Logowanie nie powiodło się. Spróbuj ponownie.", "لم يكتمل تسجيل الدخول. حاول مجددًا.";
        FLASH_NO_EMAIL: "That account has no verified email address. Verify one there first.", "To konto nie ma potwierdzonego adresu e-mail. Najpierw go potwierdź.", "ليس لهذا الحساب بريد موثّق. وثّقه هناك أولًا.";

        // When things go wrong
        NOT_FOUND: "There is no page here", "Nie ma tu strony", "لا توجد صفحة هنا";
        NOT_FOUND_TEXT: "The address may be mistyped, or the page has moved.", "Adres może być błędny albo strona została przeniesiona.", "قد يكون العنوان خاطئًا أو نُقلت الصفحة.";
        FEED_DOWN: "No prices right now", "Chwilowo brak cen", "لا أسعار حاليًا";
        FEED_DOWN_TEXT: "The market data provider isn't answering. Try again in a minute.", "Dostawca danych rynkowych nie odpowiada. Spróbuj za minutę.", "مزود بيانات السوق لا يستجيب. حاول بعد دقيقة.";

        // Emails
        WELCOME_SUBJECT: "Welcome to RustyStock, {}", "Witaj w RustyStock, {}", "أهلًا بك في RustyStock، {}";
        WELCOME_TEXT: "Your account is ready. Star a few stocks and you can follow them from one page, and set alerts for the prices you care about.", "Konto jest gotowe. Oznacz kilka spółek gwiazdką, śledź je na jednej stronie i ustaw alerty cenowe.", "حسابك جاهز. ضع نجمة على بعض الأسهم لتتابعها من صفحة واحدة، واضبط تنبيهات للأسعار التي تهمك.";
        WELCOME_BUTTON: "Open your watchlist", "Otwórz obserwowane", "فتح قائمة المتابعة";
        EMAIL_ALERT_BODY: "{name} is at {price}.", "{name}: cena wynosi {price}.", "سعر {name} الآن {price}.";
        EMAIL_ALERT_FOOTER: "This alert went off once and is now finished.", "Ten alert zadziałał raz i jest zakończony.", "انطلق هذا التنبيه مرة واحدة وانتهى.";
        OPEN_SYMBOL: "Open {}", "Otwórz {}", "فتح {}";
        EMAIL_DIGEST_SUBJECT: "Your week in the markets", "Twój tydzień na rynkach", "أسبوعك في الأسواق";
        EMAIL_DIGEST_MOVES: "The last five sessions", "Ostatnie pięć sesji", "آخر خمس جلسات";
        EMAIL_DIGEST_FOOTER: "You asked for this email every Monday.", "Otrzymujesz tę wiadomość w poniedziałki na własną prośbę.", "طلبتَ هذه الرسالة كل يوم اثنين.";
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_browser_preferences() {
        for (header, expected) in [
            ("pl-PL,pl;q=0.9,en;q=0.8", Lang::Pl),
            ("ar-LB", Lang::Ar),
            ("fr-FR,ar;q=0.5", Lang::Ar),
            ("de", Lang::En),
            ("", Lang::En),
        ] {
            assert_eq!(Lang::from_accept_language(header), expected, "{header}");
        }
    }

    /// A translation that drops `{price}` would silently lose the price.
    #[test]
    fn translations_keep_their_placeholders() {
        let holes = |text: &str| {
            let mut found: Vec<String> = text
                .split('{')
                .skip(1)
                .filter_map(|part| part.split_once('}').map(|(name, _)| name.to_owned()))
                .collect();
            found.sort();
            found
        };
        for (name, message) in m::EVERY {
            let english = holes(Lang::En.t(*message));
            for lang in Lang::ALL {
                let text = lang.t(*message);
                assert!(!text.is_empty(), "{name} is empty in {lang:?}");
                assert_eq!(holes(text), english, "{name} in {lang:?}");
            }
        }
    }
}
