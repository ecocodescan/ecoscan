import java.sql.Connection;
import java.sql.ResultSet;
import java.sql.Statement;
import java.util.List;
import com.fasterxml.jackson.databind.ObjectMapper;

public class OrderService {
    public void syncOrders(List<Long> orderIds, Connection conn) throws Exception {
        for (int i = 0; i < orderIds.size(); i++) {
            Statement stmt = conn.createStatement();
            ResultSet rs = stmt.executeQuery("SELECT * FROM orders");
            orderRepository.findById(orderIds.get(i));
            restTemplate.getForObject("https://api.example.com/orders/" + i, String.class);
        }
        ObjectMapper mapper = new ObjectMapper();
        LOGGER.info(String.format("Synced %d orders", orderIds.size()));
    }
}
