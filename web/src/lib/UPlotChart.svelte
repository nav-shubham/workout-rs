<script lang="ts">
  import uPlot from 'uplot';
  import 'uplot/dist/uPlot.min.css';

  interface Props {
    labels: string[];
    series: {
      label: string;
      values: (number | null)[];
      stroke: string;
      fill?: string;
      dash?: number[];
      bars?: boolean;
      width?: number;
    }[];
    height?: number;
    yLabel?: string;
    compact?: boolean;
  }

  let { labels, series, height = 260, yLabel = '', compact = false }: Props = $props();
  let container: HTMLDivElement | undefined = $state();
  let plot: uPlot | null = null;

  function buildPlot() {
    if (!container) return;
    if (plot) {
      plot.destroy();
      plot = null;
    }
    if (labels.length === 0 || series.length === 0) return;

    const width = Math.max(240, Math.floor(container.clientWidth || 640));
    const xs = labels.map((_, i) => i);
    const data: uPlot.AlignedData = [xs, ...series.map((s) => s.values)];

    const uSeries: uPlot.Series[] = [
      {
        label: 'Date',
        value: (_self, raw) => {
          if (raw === null || raw === undefined) return '';
          return labels[Math.round(raw)] ?? '';
        },
      },
      ...series.map((s) => {
        const base: uPlot.Series = {
          label: s.label,
          stroke: s.stroke,
          fill: s.fill,
          width: s.width ?? 2,
          dash: s.dash,
          points: {
            show: !s.bars && labels.length <= 40,
            size: compact ? 4 : 6,
            fill: s.stroke,
            stroke: '#0b0e14',
            width: 1,
          },
        };
        if (s.bars) {
          base.paths = uPlot.paths.bars?.({ size: [0.6, 40] });
          base.fill = s.fill ?? s.stroke;
        }
        return base;
      }),
    ];

    const opts: uPlot.Options = {
      width,
      height,
      padding: compact ? [8, 8, 4, 4] : [14, 16, 8, 8],
      legend: { show: !compact },
      cursor: {
        show: !compact,
        drag: { x: false, y: false },
      },
      scales: {
        x: {
          time: false,
          range: (_self, min, max) => {
            if (min === max) return [min - 0.5, max + 0.5];
            return [min - 0.3, max + 0.3];
          },
        },
        y: {
          auto: true,
        },
      },
      axes: [
        {
          show: !compact,
          stroke: '#8b97ad',
          grid: { show: false },
          ticks: { show: true, stroke: '#252e40' },
          splits: (_self, _axisIdx, scaleMin, scaleMax) => {
            const out: number[] = [];
            const start = Math.max(0, Math.ceil(scaleMin));
            const end = Math.min(labels.length - 1, Math.floor(scaleMax));
            const step = Math.max(1, Math.ceil((end - start + 1) / 8));
            for (let i = start; i <= end; i += step) out.push(i);
            return out;
          },
          values: (_self, splits) => splits.map((v) => labels[v]?.slice(5) ?? ''),
        },
        {
          show: !compact,
          label: yLabel || undefined,
          stroke: '#8b97ad',
          grid: { show: true, stroke: 'rgba(148,163,184,0.12)' },
          ticks: { show: false },
          size: 54,
        },
      ],
      series: uSeries,
    };

    plot = new uPlot(opts, data, container);
  }

  $effect(() => {
    // Track reactive props
    void labels;
    void series;
    void height;
    void yLabel;
    void compact;
    buildPlot();

    const ro =
      container && typeof ResizeObserver !== 'undefined'
        ? new ResizeObserver(() => {
            if (plot && container) {
              plot.setSize({ width: Math.max(240, Math.floor(container.clientWidth)), height });
            }
          })
        : null;
    if (ro && container) ro.observe(container);

    return () => {
      ro?.disconnect();
      if (plot) {
        plot.destroy();
        plot = null;
      }
    };
  });
</script>

<div class="w-full uplot-dark" bind:this={container}></div>

<style>
  .uplot-dark :global(.u-legend) {
    color: #94a3b8;
    font-size: 0.78rem;
    margin-top: 0.35rem;
  }
  .uplot-dark :global(.u-legend th) {
    font-weight: 500;
  }
  .uplot-dark :global(.u-wrap) {
    background: transparent;
  }
</style>
