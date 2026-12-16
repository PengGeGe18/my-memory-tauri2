import { boot } from "./app";
import "./style.css";

boot().catch((err) => {
  const host = document.getElementById("page");
  if (host) host.textContent = String(err);
});
