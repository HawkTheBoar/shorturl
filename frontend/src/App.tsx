import { useState } from 'react';
import { Link } from 'react-router-dom';
import './App.css';
import axios, { AxiosError } from 'axios';

type ShortenResponse = {
  short_url: string;
};

function App() {
  const target = 'http://localhost:3000/shorten';
  const [url, setUrl] = useState('');
  const [shortened, setShortened] = useState<string | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [loading, setLoading] = useState(false);
  const [copied, setCopied] = useState(false);

  const submitForm = async (e: React.FormEvent<HTMLFormElement>) => {
    e.preventDefault();
    setError(null);
    setShortened(null);
    setLoading(true);
    try {
      const res = await axios.post<ShortenResponse>(target, { url });
      setShortened(res.data.short_url);
    } catch (err) {
      const axiosErr = err as AxiosError<{ error?: string }>;
      const msg = axiosErr.response?.data?.error ?? axiosErr.message ?? 'something went wrong';
      setError(msg);
    } finally {
      setLoading(false);
    }
  };

  const handleCopy = () => {
    if (!shortened) return;
    navigator.clipboard.writeText(shortened).then(() => {
      setCopied(true);
      setTimeout(() => setCopied(false), 1500);
    });
  };

  return (
    <div className="card">
      <div className="header">
        <div className="title">[ snip ]</div>
        <div className="subtitle">url shortener &mdash; paste long, get short</div>
      </div>

      <hr className="divider" />

      <form className="form" onSubmit={submitForm}>
        <label className="label" htmlFor="url-input">long url</label>
        <input
          id="url-input"
          className="input"
          type="text"
          placeholder="https://example.com/very/long/url"
          value={url}
          onChange={(e) => setUrl(e.target.value)}
          required
        />
        <button className="btn" type="submit" disabled={loading}>
          {loading ? 'snipping...' : '✂ snip'}
        </button>
      </form>

      {error && <div className="error">! {error}</div>}

      {shortened && (
        <div className="result">
          <div className="result-label">shortened url</div>
          <div className="result-row">
            <a className="result-url" href={shortened} target="_blank" rel="noopener noreferrer">
              {shortened}
            </a>
            <button className={`copy-btn${copied ? ' copied' : ''}`} onClick={handleCopy}>
              {copied ? 'copied!' : 'copy'}
            </button>
          </div>
          <div className="result-stats-link">
            <Link to={`/${shortened.split('/').pop()}/stats`}>↗ stats</Link>
          </div>
        </div>
      )}

      <div className="footer">made with rust &amp; react &mdash; {new Date().getFullYear()}</div>
    </div>
  );
}

export default App;
