import { useEffect, useState } from 'react';
import { useParams, Link } from 'react-router-dom';
import axios, { AxiosError } from 'axios';
import './Stats.css';

type AccessByDate = { date: string; count: number };
type AccessByIp = { ip: string; count: number };

type StatsData = {
  url: string;
  created_at: number;
  total_accesses: number;
  accesses_by_date: AccessByDate[];
  accesses_by_ip: AccessByIp[];
};

function formatDate(unix: number): string {
  return new Date(unix * 1000).toISOString().slice(0, 10);
}

function BarChart({ data }: { data: AccessByDate[] }) {
  const max = Math.max(...data.map(d => d.count), 1);
  return (
    <div className="chart">
      {data.map(row => (
        <div className="chart-row" key={row.date}>
          <span className="chart-label">{row.date}</span>
          <div className="chart-bar-wrap">
            <div
              className="chart-bar"
              style={{ width: `${(row.count / max) * 100}%` }}
            />
          </div>
          <span className="chart-count">{row.count}</span>
        </div>
      ))}
    </div>
  );
}

function Stats() {
  const { hash } = useParams<{ hash: string }>();
  const [stats, setStats] = useState<StatsData | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [loading, setLoading] = useState(true);

  useEffect(() => {
    axios
      .get<StatsData>(`http://localhost:3000/${hash}/stats`)
      .then(res => setStats(res.data))
      .catch((err: AxiosError<string>) => {
        setError(err.response?.data ?? err.message ?? 'something went wrong');
      })
      .finally(() => setLoading(false));
  }, [hash]);

  return (
    <div className="card">
      <div className="header">
        <div className="title">[ snip ] / stats</div>
        <div className="subtitle">access statistics for <code>{hash}</code></div>
      </div>

      <hr className="divider" />

      {loading && <div className="stats-loading">loading...</div>}

      {error && <div className="error">! {error}</div>}

      {stats && (
        <>
          <table className="meta-table">
            <tbody>
              <tr>
                <td className="meta-key">url</td>
                <td className="meta-val">
                  <a href={stats.url} target="_blank" rel="noopener noreferrer" className="meta-url">
                    {stats.url.length > 48 ? stats.url.slice(0, 48) + '…' : stats.url}
                  </a>
                </td>
              </tr>
              <tr>
                <td className="meta-key">created</td>
                <td className="meta-val">{stats.created_at > 0 ? formatDate(stats.created_at) : '—'}</td>
              </tr>
              <tr>
                <td className="meta-key">total hits</td>
                <td className="meta-val stats-total">{stats.total_accesses}</td>
              </tr>
            </tbody>
          </table>

          {stats.accesses_by_date.length > 0 && (
            <>
              <div className="section-label">accesses over time</div>
              <BarChart data={stats.accesses_by_date} />
            </>
          )}

          {stats.accesses_by_ip.length > 0 && (
            <>
              <div className="section-label">by ip address</div>
              <table className="ip-table">
                <tbody>
                  {stats.accesses_by_ip.map(row => (
                    <tr key={row.ip}>
                      <td className="ip-addr">{row.ip}</td>
                      <td className="ip-count">{row.count}</td>
                    </tr>
                  ))}
                </tbody>
              </table>
            </>
          )}

          {stats.total_accesses === 0 && (
            <div className="stats-empty">no accesses recorded yet.</div>
          )}
        </>
      )}

      <hr className="divider" />
      <div className="back-link">
        <Link to="/">← back to snip</Link>
      </div>
    </div>
  );
}

export default Stats;
