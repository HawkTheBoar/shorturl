import { useState } from 'react';
import './App.css'
import axios from 'axios';

type ShortenResponse = {
    short_url: string;
}
function App() {
  // const [count, setCount] = useState(0)
  const target = "http://localhost:3000/shorten";
  const [url, setUrl] = useState<string | null>(null);
  const [shortened, setShortened] = useState<string | null>(null);

  const submitForm = async (e: React.FormEvent<HTMLFormElement>) => {
     e.preventDefault();
     const res = await axios.post<ShortenResponse>(target, { url: url });
     switch (res.status) {
        case 200: 
            setShortened(res.data.short_url);
            break; 
        default: 
            console.log("undefined behaviour for ts");
            break;
     }
  };
  return (
    <>
        {shortened && <p>Your shortened url: {shortened}</p>}
        <form method='POST' onSubmit={submitForm}>
            <input placeholder='Enter url' onChange={(e) => {setUrl(e.currentTarget.value)}}/>
            <button type='submit'>Submit</button>
        </form>
    </>
  )
}

export default App
