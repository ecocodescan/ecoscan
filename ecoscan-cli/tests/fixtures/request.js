function loadOrders() {
  const request = new window.XMLHttpRequest();
  request.open("GET", "/orders", false);
  request.send();
  return request.responseText;
}
