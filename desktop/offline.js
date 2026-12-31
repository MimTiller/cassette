const home = new URLSearchParams(location.search).get('home');
const again = () => { location.href = home; };
document.querySelector('button').addEventListener('click', again);
setTimeout(again, 10000);
