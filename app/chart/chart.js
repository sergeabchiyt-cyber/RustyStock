// The one chart of the app, set up in its colors. `show` gets everything there is to draw.
"use strict";
{
  const { createChart, CandlestickSeries, AreaSeries, LineSeries, HistogramSeries, CrosshairMode, LineStyle } = host.window.LightweightCharts;
  const MONO = "Inter";
  let months = [];
  let intraday = false;
  let oneDay = false;
  let hovered = -1;
  let bars = [];
  const two = (n) => String(n).padStart(2, "0");
  const day = (date) => `${date.getUTCDate()} ${months[date.getUTCMonth()]}`;
  const price = (precision) => (value) => {
    const [whole, rest] = Math.abs(value).toFixed(precision).split(".");
    const text = whole.replace(/\B(?=(\d{3})+$)/g, ",") + (rest ? `.${rest}` : "");
    return (value < 0 && /[1-9]/.test(text) ? "-" : "") + text;
  };
  const format = (precision) => ({ type: "custom", minMove: 10 ** -precision, formatter: price(precision) });
  const time = (date) => `${two(date.getUTCHours())}:${two(date.getUTCMinutes())}`;

  const chart = createChart(host.root, {
    width: 600,
    height: 400,
    layout: {
      background: { color: "#1f1e1a" }, textColor: "#9d9b94", fontFamily: MONO, fontSize: 11, attributionLogo: false,
      panes: { separatorColor: "#32312c", separatorHoverColor: "#32312c", enableResize: false },
    },
    grid: { vertLines: { color: "#292823" }, horzLines: { color: "#292823" } },
    crosshair: {
      mode: CrosshairMode.Normal,
      vertLine: { color: "#6b6a62", width: 1, style: LineStyle.Dashed, labelBackgroundColor: "#47463f" },
      horzLine: { color: "#6b6a62", width: 1, style: LineStyle.Dashed, labelBackgroundColor: "#47463f" },
    },
    rightPriceScale: { borderVisible: false, minimumWidth: 64, entireTextOnly: true },
    timeScale: {
      borderVisible: false, rightOffset: 4, minBarSpacing: 0.8, timeVisible: true, secondsVisible: false,
      tickMarkFormatter: (at, kind) => {
        const date = new Date(at * 1000);
        if (kind === 0) return String(date.getUTCFullYear());
        if (kind === 1) return months[date.getUTCMonth()];
        // One day says which it is only under the mouse. Its name would run into the first hour.
        return kind === 2 && !oneDay ? day(date) : time(date);
      },
    },
    localization: {
      timeFormatter: (at) => {
        const date = new Date(at * 1000);
        return intraday ? `${day(date)} ${time(date)}` : `${day(date)} ${date.getUTCFullYear()}`;
      },
    },
  });
  chart.subscribeCrosshairMove((move) => { hovered = move.point && move.logical != null ? Math.round(move.logical) : -1; });

  let shown = [];
  let lines = 0;
  // The prices stay under the numbers written at the top, which take one to three rows.
  const stretch = (count) => {
    lines = count;
    const panes = chart.panes();
    const height = ((chart.options().height - 26) * 3.2) / (2.2 + panes.length);
    const rows = lines ? (lines > 4 ? 3 : 2) : 1;
    const top = Math.min((10 + 18 * rows) / height, 0.3);
    panes.forEach((pane, at) => {
      pane.setStretchFactor(at ? 1 : 3.2);
      pane.priceScale("right").applyOptions({ entireTextOnly: true, scaleMargins: at ? { top: 0.2, bottom: 0.12 } : { top, bottom: 0.2 } });
    });
  };
  const points = (values) => bars.map((bar, i) => (values[i] == null ? { time: bar.time } : { time: bar.time, value: values[i] }));

  globalThis.app = {
    /** Keeps the same days in view. */
    size(width, height) {
      const kept = chart.timeScale().getVisibleLogicalRange();
      chart.resize(width, height, true);
      stretch(lines);
      if (kept) chart.timeScale().setVisibleLogicalRange(kept);
    },
    hovered: () => (hovered >= 0 && hovered < bars.length ? hovered : -1),
    show(text) {
      const data = JSON.parse(text);
      const kept = data.keep ? chart.timeScale().getVisibleLogicalRange() : null;
      ({ months, intraday, bars } = data);
      const date = (bar) => Math.floor((bar?.time ?? 0) / 86400);
      oneDay = intraday && date(bars[data.from]) === date(bars.at(-1));
      // It remembers the dates it wrote, also in another language.
      chart.timeScale().applyOptions({});
      for (const series of shown.reverse()) chart.removeSeries(series);
      while (chart.panes().length > 1) chart.removePane(chart.panes().length - 1);
      shown = [];
      const add = (kind, options, values, pane = 0) => {
        const series = chart.addSeries(kind, options, pane);
        series.setData(values);
        shown.push(series);
        return series;
      };
      const quiet = { priceLineVisible: false, lastValueVisible: false, crosshairMarkerVisible: false };
      const priceFormat = format(data.precision);
      const { up, down } = data;

      if (data.volume) {
        const volume = add(HistogramSeries, { ...quiet, priceScaleId: "volume", priceFormat: { type: "volume" } },
          bars.map((bar) => ({ time: bar.time, value: bar.volume, color: (bar.close >= bar.open ? up : down) + "40" })));
        volume.priceScale().applyOptions({ scaleMargins: { top: 0.84, bottom: 0 } });
      }
      if (data.candles) {
        add(CandlestickSeries, { upColor: up, downColor: down, wickUpColor: up, wickDownColor: down, borderVisible: false, priceFormat, priceLineStyle: LineStyle.Dotted }, bars);
      } else {
        const color = data.rising ? up : down;
        add(AreaSeries, { lineColor: color, topColor: color + "47", bottomColor: color + "00", lineWidth: 2, priceFormat, priceLineStyle: LineStyle.Dotted, crosshairMarkerBackgroundColor: color, crosshairMarkerBorderColor: "#1f1e1a" },
          bars.map((bar) => ({ time: bar.time, value: bar.close })));
      }
      for (const line of data.lines) add(LineSeries, { ...quiet, color: line.color, lineWidth: line.width, priceFormat }, points(line.values));
      data.panes.forEach((pane, at) => {
        for (const line of pane.lines) {
          const values = points(line.values);
          const series = line.bars
            ? add(HistogramSeries, { ...quiet, priceFormat: format(2) }, values.map((point) => ({ ...point, color: (point.value >= 0 ? up : down) + "80" })), at + 1)
            : add(LineSeries, { ...quiet, lastValueVisible: true, color: line.color, lineWidth: 1, priceFormat: format(2) }, values, at + 1);
          if (line === pane.lines[0]) for (const price of pane.levels) series.createPriceLine({ price, color: "#47463f", lineWidth: 1, lineStyle: LineStyle.Dashed, axisLabelVisible: false });
        }
      });
      stretch(data.lines.length);
      if (kept) chart.timeScale().setVisibleLogicalRange(kept);
      else if (data.from > 0) chart.timeScale().setVisibleLogicalRange({ from: data.from - 0.5, to: bars.length + (bars.length - data.from) * 0.03 });
      else chart.timeScale().fitContent();
    },
    /** Where each pane starts, for its name. */
    panes: () => JSON.stringify(chart.panes().map((pane) => pane.getHTMLElement()?.getBoundingClientRect().y ?? 0)),
  };
}
